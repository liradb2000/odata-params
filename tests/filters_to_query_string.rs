use odata_params::bigdecimal::BigDecimal;
use odata_params::chrono::{NaiveDate, NaiveTime, TimeZone, Utc};
use odata_params::filters::{to_query_string, CompareOperator, Expr, Value};

#[test]
fn or_grouping() {
    let expr = Expr::Or(
        Box::new(Expr::Compare(
            Box::new(Expr::Identifier("name".to_owned())),
            CompareOperator::Equal,
            Box::new(Expr::Value(Value::String("John".to_owned()))),
        )),
        Box::new(Expr::Compare(
            Box::new(Expr::Identifier("age".to_owned())),
            CompareOperator::LessThan,
            Box::new(Expr::Value(Value::Number(BigDecimal::from(25)))),
        )),
    );

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(result, "name eq 'John' or age lt 25");
}

#[test]
fn and_grouping() {
    let expr = Expr::And(
        Box::new(Expr::Compare(
            Box::new(Expr::Identifier("age".to_owned())),
            CompareOperator::GreaterThan,
            Box::new(Expr::Value(Value::Number(BigDecimal::from(30)))),
        )),
        Box::new(Expr::Compare(
            Box::new(Expr::Identifier("isActive".to_owned())),
            CompareOperator::Equal,
            Box::new(Expr::Value(Value::Bool(true))),
        )),
    );

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(result, "age gt 30 and isActive eq true");
}

#[test]
fn not_grouping() {
    let expr = Expr::Not(Box::new(Expr::Compare(
        Box::new(Expr::Identifier("name".to_owned())),
        CompareOperator::Equal,
        Box::new(Expr::Value(Value::String("John".to_owned()))),
    )));

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(result, "not name eq 'John'");
}

#[test]
fn complex_and_or_grouping() {
    let expr = Expr::Or(
        Box::new(Expr::And(
            Box::new(Expr::Compare(
                Box::new(Expr::Identifier("name".to_owned())),
                CompareOperator::Equal,
                Box::new(Expr::Value(Value::String("John".to_owned()))),
            )),
            Box::new(Expr::Compare(
                Box::new(Expr::Identifier("isActive".to_owned())),
                CompareOperator::Equal,
                Box::new(Expr::Value(Value::Bool(true))),
            )),
        )),
        Box::new(Expr::And(
            Box::new(Expr::Compare(
                Box::new(Expr::Identifier("age".to_owned())),
                CompareOperator::GreaterThan,
                Box::new(Expr::Value(Value::Number(BigDecimal::from(30)))),
            )),
            Box::new(Expr::Compare(
                Box::new(Expr::Identifier("age".to_owned())),
                CompareOperator::LessThan,
                Box::new(Expr::Value(Value::Number(BigDecimal::from(50)))),
            )),
        )),
    );

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(
        result,
        "(name eq 'John' and isActive eq true) or (age gt 30 and age lt 50)"
    );
}

#[test]
fn simple_comparison() {
    let expr = Expr::Compare(
        Box::new(Expr::Identifier("age".to_owned())),
        CompareOperator::GreaterThan,
        Box::new(Expr::Value(Value::Number(BigDecimal::from(30)))),
    );

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(result, "age gt 30");
}

#[test]
fn nested_grouping() {
    let expr = Expr::And(
        Box::new(Expr::Or(
            Box::new(Expr::Function(
                "startswith".to_owned(),
                vec![
                    Expr::Identifier("name".to_owned()),
                    Expr::Value(Value::String("J".to_owned())),
                ],
            )),
            Box::new(Expr::Compare(
                Box::new(Expr::Identifier("age".to_owned())),
                CompareOperator::LessThan,
                Box::new(Expr::Value(Value::Number(BigDecimal::from(25)))),
            )),
        )),
        Box::new(Expr::Compare(
            Box::new(Expr::Identifier("isActive".to_owned())),
            CompareOperator::Equal,
            Box::new(Expr::Value(Value::Bool(true))),
        )),
    );

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(
        result,
        "(startswith(name, 'J') or age lt 25) and isActive eq true"
    );
}

#[test]
fn function_call_startswith() {
    let expr = Expr::Function(
        "startswith".to_owned(),
        vec![
            Expr::Identifier("name".to_owned()),
            Expr::Value(Value::String("J".to_owned())),
        ],
    );

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(result, "startswith(name, 'J')");
}

#[test]
fn multiple_functions() {
    let expr = Expr::Compare(
        Box::new(Expr::Function(
            "concat".to_owned(),
            vec![
                Expr::Function(
                    "concat".to_owned(),
                    vec![
                        Expr::Identifier("City".to_owned()),
                        Expr::Value(Value::String(", ".to_owned())),
                    ],
                ),
                Expr::Identifier("Country".to_owned()),
            ],
        )),
        CompareOperator::Equal,
        Box::new(Expr::Value(Value::String("Berlin, Germany".to_owned()))),
    );

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(
        result,
        "concat(concat(City, ', '), Country) eq 'Berlin, Germany'"
    );
}

#[test]
fn function_with_and_or() {
    let expr = Expr::And(
        Box::new(Expr::Function(
            "startswith".to_owned(),
            vec![
                Expr::Identifier("name".to_owned()),
                Expr::Value(Value::String("J".to_owned())),
            ],
        )),
        Box::new(Expr::Or(
            Box::new(Expr::Compare(
                Box::new(Expr::Identifier("age".to_owned())),
                CompareOperator::LessThan,
                Box::new(Expr::Value(Value::Number(BigDecimal::from(25)))),
            )),
            Box::new(Expr::Compare(
                Box::new(Expr::Identifier("isActive".to_owned())),
                CompareOperator::Equal,
                Box::new(Expr::Value(Value::Bool(true))),
            )),
        )),
    );

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(
        result,
        "startswith(name, 'J') and (age lt 25 or isActive eq true)"
    );
}

#[test]
fn in_operator() {
    let expr = Expr::In(
        Box::new(Expr::Identifier("name".to_owned())),
        vec![
            Expr::Value(Value::String("Milk".to_owned())),
            Expr::Value(Value::String("Cheese".to_owned())),
        ],
    );

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(result, "name in ('Milk', 'Cheese')");
}

#[test]
fn boolean() {
    let expr = Expr::Compare(
        Box::new(Expr::Identifier("isValid".to_owned())),
        CompareOperator::Equal,
        Box::new(Expr::Value(Value::Bool(true))),
    );

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(result, "isValid eq true");
}

#[test]
fn number() {
    let expr = Expr::Compare(
        Box::new(Expr::Identifier("age".to_owned())),
        CompareOperator::NotEqual,
        Box::new(Expr::Value(Value::Number(BigDecimal::from(42)))),
    );

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(result, "age ne 42");
}

#[test]
fn nested_not() {
    let expr = Expr::Not(Box::new(Expr::Not(Box::new(Expr::Compare(
        Box::new(Expr::Identifier("isActive".to_owned())),
        CompareOperator::Equal,
        Box::new(Expr::Value(Value::Bool(true))),
    )))));

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(result, "not not isActive eq true");
}

#[test]
fn datetime() {
    let datetime = Utc.with_ymd_and_hms(2023, 6, 25, 13, 0, 0).unwrap();
    let expr = Expr::Compare(
        Box::new(Expr::Identifier("created".to_owned())),
        CompareOperator::Equal,
        Box::new(Expr::Value(Value::DateTime(datetime))),
    );

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(result, "created eq 2023-06-25T13:00:00.000Z");
}

#[test]
fn date() {
    let date = NaiveDate::from_ymd_opt(2023, 6, 25).expect("valid date");
    let expr = Expr::Compare(
        Box::new(Expr::Identifier("birthdate".to_owned())),
        CompareOperator::Equal,
        Box::new(Expr::Value(Value::Date(date))),
    );

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(result, "birthdate eq 2023-06-25");
}

#[test]
fn time() {
    let time = NaiveTime::from_hms_opt(13, 0, 0).expect("valid time");
    let expr = Expr::Compare(
        Box::new(Expr::Identifier("startTime".to_owned())),
        CompareOperator::Equal,
        Box::new(Expr::Value(Value::Time(time))),
    );

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(result, "startTime eq 13:00:00");
}

#[test]
fn null_value() {
    let expr = Expr::Compare(
        Box::new(Expr::Identifier("description".to_owned())),
        CompareOperator::Equal,
        Box::new(Expr::Value(Value::Null)),
    );

    let result = to_query_string(&expr).expect("valid filter");
    assert_eq!(result, "description eq null");
}

/// The writer emits exactly what the parser reads: `\\`, `\'`, `\n`, `\r`,
/// `\t`; never `''` (the parser refuses it) and never `\u`.
#[test]
fn string_literals_round_trip_through_the_parser() {
    use odata_params::filters::parse_str;
    for text in [
        "Men's",
        r"C:\TEMP\a",
        r"back\nslash-n",
        "real\nnewline",
        "cr\r tab\t end",
        r"\'",
        "'",
        "''",
        r"\\",
        "tail\\",
        "uni \u{3a9} \u{1F600}",
        "",
    ] {
        let expr = Expr::Compare(
            Box::new(Expr::Identifier("name".to_owned())),
            CompareOperator::Equal,
            Box::new(Expr::Value(Value::String(text.to_owned()))),
        );
        let written = to_query_string(&expr).expect("valid filter");
        assert!(!written.contains(r"\u"), "{written}");
        assert_eq!(parse_str(&written).expect(&written), expr, "{written}");
    }
}

#[test]
fn string_literal_text_is_the_documented_escape_set() {
    let w = |s: &str| {
        to_query_string(&Expr::Value(Value::String(s.to_owned()))).expect("valid filter")
    };
    assert_eq!(w("Men's"), r"'Men\'s'");
    assert_eq!(w(r"C:\TEMP\a"), r"'C:\\TEMP\\a'");
    assert_eq!(w(r"\n"), r"'\\n'");
    assert_eq!(w("a\nb\r\tc"), r"'a\nb\r\tc'");
}

/// The standard `''` stays refused, loudly.
#[test]
fn doubled_quote_stays_refused() {
    assert!(odata_params::filters::parse_str("name eq 'Men''s'").is_err());
}

fn id(name: &str) -> Expr {
    Expr::Identifier(name.to_owned())
}

fn and(lhs: Expr, rhs: Expr) -> Expr {
    Expr::And(lhs.into(), rhs.into())
}

fn or(lhs: Expr, rhs: Expr) -> Expr {
    Expr::Or(lhs.into(), rhs.into())
}

fn not(expr: Expr) -> Expr {
    Expr::Not(expr.into())
}

#[test]
fn brackets_only_where_needed() {
    let (a, b, c) = (|| id("a"), || id("b"), || id("c"));
    for (expr, text) in [
        (and(a(), and(b(), c())), "a and b and c"),
        (and(and(a(), b()), c()), "a and b and c"),
        (or(a(), or(b(), c())), "a or b or c"),
        (or(or(a(), b()), c()), "a or b or c"),
        (and(or(a(), b()), c()), "(a or b) and c"),
        (and(a(), or(b(), c())), "a and (b or c)"),
        (not(and(a(), b())), "not (a and b)"),
        (not(or(a(), b())), "not (a or b)"),
        (not(and(a(), and(b(), c()))), "not (a and b and c)"),
        (and(not(a()), b()), "not a and b"),
    ] {
        assert_eq!(to_query_string(&expr).expect("valid filter"), text);
    }
}

/// Every tree of `and`, `or` and `not` up to two joins deep.
#[test]
fn printing_and_parsing_again_keeps_the_meaning() {
    fn holds(expr: &Expr, row: u8) -> bool {
        match expr {
            Expr::And(lhs, rhs) => holds(lhs, row) && holds(rhs, row),
            Expr::Or(lhs, rhs) => holds(lhs, row) || holds(rhs, row),
            Expr::Not(expr) => !holds(expr, row),
            Expr::Identifier(name) => row & (1 << (name.as_bytes()[0] - b'a')) != 0,
            other => panic!("unexpected {other:?}"),
        }
    }

    let mut trees = vec![id("a"), id("b"), id("c")];
    for _ in 0..2 {
        let smaller = trees.clone();
        trees.extend(smaller.iter().cloned().map(not));
        for lhs in &smaller {
            for rhs in &smaller {
                trees.push(and(lhs.clone(), rhs.clone()));
                trees.push(or(lhs.clone(), rhs.clone()));
            }
        }
    }

    for tree in &trees {
        let written = to_query_string(tree).expect("valid filter");
        let parsed = odata_params::filters::parse_str(&written).expect(&written);
        for row in 0..8 {
            assert_eq!(
                holds(&parsed, row),
                holds(tree, row),
                "{tree:?} -> {written}"
            );
        }
    }
}
