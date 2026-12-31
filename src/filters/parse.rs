use super::{CompareOperator, Expr, LambdaOperator, ParseError, Value};
use bigdecimal::BigDecimal;
use chrono::{DateTime, FixedOffset, NaiveDate, NaiveTime, Utc};
use std::cell::Cell;
use std::str::FromStr;
use uuid::Uuid;

/// The most levels a filter may have. A bracket, a `not`, a call, a lambda and
/// an `in` list are one level each, and so is every `and` and `or` in a chain,
/// which nests to the right. Every step that walks the tree recurses once per
/// level, and running out of stack ends the whole process: a debug build of cms
/// does so at about 300 levels on a 2 MiB thread.
pub const MAX_DEPTH: usize = 100;

/// Parses an OData v4 `$filter` expression string into an `Expr` AST.
///
/// A result containing the parsed `Expr` on success, or an `Error` on failure.
/// A filter of more than [`MAX_DEPTH`] levels is refused as `TooDeep`.
///
/// ```
/// use odata_params::filters::parse_str;
///
/// let filter = "name eq 'John' and isActive eq true";
/// let result = parse_str(filter).expect("valid filter tree");
/// ```
pub fn parse_str(query: impl AsRef<str>) -> Result<Expr, ParseError> {
    let too_deep = Cell::new(false);
    match odata_filter::parse_str(query.as_ref().trim(), &too_deep) {
        _ if too_deep.get() => Err(ParseError::TooDeep),
        Ok(expr) => expr,
        Err(_error) => Err(ParseError::Parsing),
    }
}

enum AfterValueExpr {
    Compare(CompareOperator, Box<Expr>),
    In(Vec<Expr>),
    End,
}

peg::parser! {
    /// Parses OData v4 `$filter` expressions.
    /// `too_deep` is set once a filter has more than `MAX_DEPTH` levels. The
    /// `depth` of a rule is how many more levels it may open.
    grammar odata_filter(too_deep: &Cell<bool>) for str {
        use super::{Expr, CompareOperator, LambdaOperator, Value, ParseError, MAX_DEPTH};

        /// Entry point for parsing a filter expression string.
        pub(super) rule parse_str() -> Result<Expr, ParseError>
            = filter(MAX_DEPTH)

        /// Opens one more level: the depth left inside it.
        rule level(depth: usize) -> usize
            = {? depth.checked_sub(1).ok_or_else(|| { too_deep.set(true); "fewer levels" }) }

        /// Parses a filter expression. As in OData, `not` binds tighter than
        /// `and`, and `and` tighter than `or`. `A or B or C` nests to the right.
        rule filter(depth: usize) -> Result<Expr, ParseError>
            = l:and_expr(depth) r:(_ "or" _ d:level(depth) r:filter(d) { r })? {
                match r {
                    Some(r) => Ok(Expr::Or(Box::new(l?), Box::new(r?))),
                    None => l,
                }
            }

        /// Parses the operands of an `or`. `A and B and C` nests to the right.
        rule and_expr(depth: usize) -> Result<Expr, ParseError>
            = l:not_expr(depth) r:(_ "and" _ d:level(depth) r:and_expr(d) { r })? {
                match r {
                    Some(r) => Ok(Expr::And(Box::new(l?), Box::new(r?))),
                    None => l,
                }
            }

        /// Parses the operands of an `and`. A space or bracket must follow
        /// `not`, so that `notes` is an identifier.
        rule not_expr(depth: usize) -> Result<Expr, ParseError>
            = "not" &[' '|'\t'|'\n'|'\r'|'('] _ d:level(depth) e:not_expr(d) { Ok(Expr::Not(Box::new(e?))) }
            / any_expr(depth)

        /// Parses any expression, including grouped expressions and value expressions.
        rule any_expr(depth: usize) -> Result<Expr, ParseError>
            = "(" _ d:level(depth) e:filter(d) _ ")" { e }
            / l:value_expr(depth) _ r:after_value_expr(depth) { Ok(match r? {
                AfterValueExpr::Compare(op, r) => Expr::Compare(Box::new(l?), op, r),
                AfterValueExpr::In(r) => Expr::In(Box::new(l?), r),
                AfterValueExpr::End => l?,
            }) }

        /// Parses an expression that comes after a value.
        rule after_value_expr(depth: usize) -> Result<AfterValueExpr, ParseError>
            = op:comparison_op() _ r:value_expr(depth) { Ok(AfterValueExpr::Compare(op, Box::new(r?))) }
            / "in" _ "(" _ d:level(depth) r:filter_list(d) _ ")" { Ok(AfterValueExpr::In(r?)) }
            / { Ok(AfterValueExpr::End) }

        /// Parses a value expression, which can be a function call, a lambda, a value, an alias, or an identifier.
        rule value_expr(depth: usize) -> Result<Expr, ParseError>
            = function_call(depth)
            / lambda_expr(depth)
            / v:value() { Ok(Expr::Value(v?)) }
            / alias_expr()
            / i:identifier() { Ok(Expr::Identifier(i)) }

        /// Parses a comparison operator.
        rule comparison_op() -> CompareOperator
            = "eq" { CompareOperator::Equal }
            / "ne" { CompareOperator::NotEqual }
            / "gt" { CompareOperator::GreaterThan }
            / "ge" { CompareOperator::GreaterOrEqual }
            / "lt" { CompareOperator::LessThan }
            / "le" { CompareOperator::LessOrEqual }
            / "has" { CompareOperator::Has }

        /// Parses a function call with a name and arguments.
        rule function_call(depth: usize) -> Result<Expr, ParseError>
            = f:identifier() _ "(" _ d:level(depth) l:filter_list(d) _ ")" { Ok(Expr::Function(f, l?)) }

        /// Parses a lambda expression (any/all).
        rule lambda_expr(depth: usize) -> Result<Expr, ParseError>
            = i:identifier() "/" method:lambda_method() "(" _ v:identifier() _ ":" _ d:level(depth) e:filter(d) _ ")" {
                Ok(Expr::Lambda(Box::new(Expr::Identifier(i)), method, v, Box::new(e?)))
            }

        rule lambda_method() -> LambdaOperator
            = "any" { LambdaOperator::Any }
            / "all" { LambdaOperator::All }

        /// Parses a parameter alias.
        rule alias_expr() -> Result<Expr, ParseError>
            = "@" i:identifier() { Ok(Expr::Alias(format!("@{}", i))) }

        /// Parses an identifier.
        ///
        /// GVCS R6 (2026-07-25): widened from ASCII-only to arbitrary
        /// UNICODE. The IFC plugin keys `pset_*`/`qto_*` columns by the
        /// ORIGINAL property-set and property names — Korean included
        /// (`pset_치수_길이.값`) — and the previous class
        /// (`[a-zA-Z_][a-zA-Z_0-9]+`) could not parse them, so the whole
        /// predicate failed to parse and was SILENTLY dropped, degrading
        /// to an unfiltered full scan.
        ///
        /// Three widenings, each load-bearing:
        ///   * `is_alphabetic()` / `is_alphanumeric()` — Unicode letters,
        ///     so Korean/CJK/accented keys parse.
        ///   * `*` instead of `+` on the tail — a ONE-character
        ///     identifier (`w eq 5`) is legal; the old rule demanded two.
        ///   * `.` in the tail — dotted property paths (`길이.값`) are one
        ///     identifier, matching how the plugin names the column.
        ///
        /// Digits still cannot START an identifier, so numeric literals
        /// remain unambiguous.
        ///   * `\<any>` in the tail — a BACKSLASH ESCAPE, so a key may carry
        ///     any character at all. The IFC plugin escapes every character
        ///     that is not bare-legal, which makes the (set, property) -> key
        ///     mapping INJECTIVE and therefore lossless: `길이.값` stores as
        ///     `길이\.값`, distinct from the two-segment `길이.값`, and
        ///     `MATERIAL SPECIFICATION` survives as `MATERIAL\ SPECIFICATION`
        ///     rather than being flattened. The escape is matched BEFORE the
        ///     plain class so `\.` is one unit and never terminates the token.
        ///
        ///     The captured string keeps the backslashes RAW — the stored
        ///     vortex field name is escaped the same way, so a filter token and
        ///     a column name compare byte-for-byte with no unescaping step on
        ///     the lookup path. Unescaping is only for DISPLAY.
        rule identifier() -> String
            = s:$([c if c.is_alphabetic() || c == '_']
                  (['\\'] [_] / [c if c.is_alphanumeric() || c == '_' || c == '.'])*)
              { s.to_string() }

        /// Parses a value, which can be a string, datetime, date, time, number, boolean, or null.
        rule value() -> Result<Value, ParseError>
            = string_value()
            / datetime_value()
            / date_value()
            / time_value()
            / uuid_value()
            / number_value()
            / v:bool_value() { Ok(v) }
            / v:null_value() { Ok(v) }

        /// Parses a boolean value.
        rule bool_value() -> Value
            = ['t'|'T']['r'|'R']['u'|'U']['e'|'E'] { Value::Bool(true) }
            / ['f'|'F']['a'|'A']['l'|'L']['s'|'S']['e'|'E'] { Value::Bool(false) }

        /// Parses a numeric value.
        /// A decimal number: an optional minus sign (OData has no unary minus operator: subtraction is `sub`),
        /// digits, an optional fraction and an optional exponent.
        rule number_value() -> Result<Value, ParseError>
            = n:$("-"? ['0'..='9']+ ("." ['0'..='9']*)? (['e' | 'E'] ['+' | '-']? ['0'..='9']+)?) { Ok(Value::Number(BigDecimal::from_str(n).map_err(|_| ParseError::ParsingNumber)?)) }

        /// Parses a uuid value.
        rule uuid_value() -> Result<Value, ParseError>
            = id:$(hex()*<8> "-" hex()*<4> "-" hex()*<4> "-" hex()*<4> "-" hex()*<12> ) { Ok(Value::Uuid(Uuid::parse_str(id).map_err(|_| ParseError::ParsingUuid)?)) }

        /// Parses a single hexadecimal digit.
        rule hex() -> char
            = ['0'..='9'|'a'..='f'|'A'..='F']

        /// Parses a time value in the format `HH:MM:SS` or `HH:MM`.
        rule time() -> Result<NaiveTime, ParseError>
            = hm:$($(['0'..='9']*<1,2>) ":" $(['0'..='9']*<2>)) s:$(":" $(['0'..='9']*<2>))? ms:$("." $(['0'..='9']*<1,9>))? {
                match (s, ms) {
                    (Some(s), Some(ms)) => NaiveTime::parse_from_str(&format!("{hm}{s}{ms}"), "%H:%M:%S%.f"),
                    (Some(s), None) => NaiveTime::parse_from_str(&format!("{hm}{s}"), "%H:%M:%S"),
                    (None, _) => NaiveTime::parse_from_str(hm, "%H:%M"),
                }.map_err(|_| ParseError::ParsingTime)
            }

        /// Parses a time value.
        rule time_value() -> Result<Value, ParseError>
            = t:time() { Ok(Value::Time(t?)) }

        /// Parses a date value in the format `YYYY-MM-DD`.
        rule date() -> Result<NaiveDate, ParseError>
            = d:$($(['0'..='9']*<4>) "-" $(['0'..='9']*<2>) "-" $(['0'..='9']*<2>)) { NaiveDate::parse_from_str(d, "%Y-%m-%d").map_err(|_| ParseError::ParsingDate) }

        /// Parses a date value.
        rule date_value() -> Result<Value, ParseError>
            = d:date() { Ok(Value::Date(d?)) }

        /// Parses a named timezone.
        rule timezone_name() -> Result<chrono_tz::Tz, ParseError>
            = z:$(['a'..='z'|'A'..='Z'|'-'|'_'|'/'|'+']['a'..='z'|'A'..='Z'|'-'|'_'|'/'|'+'|'0'..='9']+) { z.parse::<chrono_tz::Tz>().map_err(|_| ParseError::ParsingTimeZoneNamed) }

        /// Parses a timezone offset.
        rule timezone_offset() -> Result<FixedOffset, ParseError>
            = "Z" { "+0000".parse().map_err(|_| ParseError::ParsingTimeZone) }
            / z:$($(['-'|'+']) $(['0'..='9']*<2>) ":"? $(['0'..='9']*<2>)) { z.parse().map_err(|_| ParseError::ParsingTimeZone) }
            / z:$($(['-'|'+']) $(['0'..='9']*<2>)) { format!("{z}00").parse().map_err(|_| ParseError::ParsingTimeZone) }

        /// Parses a datetime value in the format `YYYY-MM-DDTHH:MM:SSZ` or `YYYY-MM-DDTHH:MM:SS+01:00`.
        rule datetime() -> Result<DateTime<Utc>, ParseError>
            = d:date() "T" t:time() z:timezone_offset() { Ok(d?.and_time(t?).and_local_timezone(z?).earliest().ok_or(ParseError::ParsingDateTime)?.to_utc()) }
            / d:date() "T" t:time() z:timezone_name() { Ok(d?.and_time(t?).and_local_timezone(z?).earliest().ok_or(ParseError::ParsingDateTime)?.to_utc()) }

        /// Parses a datetime value.
        rule datetime_value() -> Result<Value, ParseError>
            = dt:datetime() { Ok(Value::DateTime(dt?)) }

        /// Parses a string value enclosed in single quotes. A quote inside it is
        /// `\'` and a backslash is `\\`. OData's `''` is refused on purpose.
        rule string_value() -> Result<Value, ParseError>
            = "'" s:quote_escaped_string_content()* "'" { Ok(Value::String(s.into_iter().collect::<Result<Vec<_>, _>>()?.into_iter().collect())) }

        rule quote_escaped_string_content() -> Result<char, ParseError>
            = r"\" e:escape_character() { e }
            / c:[^'\''] { Ok(c) }

        rule escape_character() -> Result<char, ParseError>
            = "'" { Ok('\'') }
            / "n" { Ok('\n') }
            / "r" { Ok('\r') }
            / "t" { Ok('\t') }
            / r"\" { Ok('\\') }
            / "u" sequence:$(hex()*<1,8>) {
                u32::from_str_radix(sequence, 16).ok().and_then(char::from_u32).ok_or(ParseError::ParsingUnicodeCodePoint)
            }

        /// Parses a null value.
        rule null_value() -> Value
            = ['n'|'N']['u'|'U']['l'|'L']['l'|'L'] { Value::Null }

        /// Parses a list of value expressions separated by commas.
        rule value_list(depth: usize) -> Result<Vec<Expr>, ParseError>
            = v:value_expr(depth) ** ( _ "," _ ) { v.into_iter().collect() }

        /// Parses a list of filter expressions separated by commas.
        rule filter_list(depth: usize) -> Result<Vec<Expr>, ParseError>
            = v:filter(depth) ** ( _ "," _ ) { v.into_iter().collect() }

        /// Matches zero or more whitespace characters.
        rule _()
            = [' '|'\t'|'\n'|'\r']*
    }
}
