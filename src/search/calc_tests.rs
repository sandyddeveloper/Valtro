use super::calc::*;

#[test]
fn sums_follow_the_usual_order() {
    assert_eq!(eval("12*7+3"), Some(87.0));
    assert_eq!(eval("(2+3)^2"), Some(25.0));
    assert_eq!(eval("2^3^2"), Some(512.0));
    assert_eq!(eval("-4+10/4"), Some(-1.5));
    assert_eq!(eval(" 1 + 2 * 3 "), Some(7.0));
}

#[test]
fn x_and_the_signs_on_keys_work_too() {
    assert_eq!(eval("6x7"), Some(42.0));
    assert_eq!(eval("6×7"), Some(42.0));
    assert_eq!(eval("42÷6"), Some(7.0));
    assert_eq!(eval("1.5*2"), Some(3.0));
    assert_eq!(eval("15%"), Some(0.15));
    assert_eq!(eval("200*15%"), Some(30.0));
}

#[test]
fn words_and_bare_numbers_are_not_sums() {
    for text in ["42", "-3", "2024 report", "notes", "", "x", "1/0", "(1+2", "1+", "2..5+1", "0^-1"] {
        assert_eq!(eval(text), None, "{text:?}");
    }
}

#[test]
fn a_minus_in_front_is_taken_after_the_power() {
    assert_eq!(eval("-2^2"), Some(-4.0));
    assert_eq!(eval("2^-1"), Some(0.5));
    assert_eq!(eval("(-2)^2"), Some(4.0));
}

#[test]
fn spaces_inside_a_number_make_it_no_sum() {
    assert_eq!(eval("1 2+3"), None);
    assert_eq!(eval(" 12 + 3 "), Some(15.0));
}

#[test]
fn dates_are_looked_for_not_worked_out() {
    for text in ["2024-12-12", "12/12/2024", "2024.12.12", "12-12-24", "31/1/2024", "1/31/2024", "2024-1-31"] {
        assert_eq!(eval(text), None, "{text:?}");
    }
    assert_eq!(eval("10/12"), Some(10.0 / 12.0));
    assert_eq!(eval("2024-12"), Some(2012.0));
}

#[test]
fn chained_sums_that_cannot_be_dates_are_worked_out() {
    assert_eq!(eval("100-20-5"), Some(75.0));
    assert_eq!(eval("100/10/2"), Some(5.0));
    assert_eq!(eval("50-40-10"), Some(0.0));
    assert_eq!(eval("8/2/2"), Some(2.0));
}

#[test]
fn a_large_integer_keeps_its_digits_in_the_result_row() {
    assert_eq!(shown(eval("1000000000000+1").unwrap()), "1000000000001");
}

#[test]
fn answers_are_written_short() {
    assert_eq!(shown(87.0), "87");
    assert_eq!(shown(-1.5), "-1.5");
    assert_eq!(shown(1.0 / 3.0), "0.3333333333");
    assert_eq!(shown(1e20), "100000000000000000000");
    assert_eq!(shown(-0.0), "0");
}

#[test]
fn a_power_cannot_turn_division_by_zero_into_an_answer() {
    for input in ["(1/0)^0", "1/(2÷0)", "1/(-0)", "(0/0)^0"] {
        assert_eq!(eval(input), None, "{input}");
    }
}

#[test]
fn invalid_powers_and_overflow_do_not_disappear_in_later_steps() {
    for input in ["((-1)^0.5)^0", "1/(10^999)", "1/(10^200 * 10^200)", "1/(10^308 + 10^308)"] {
        assert_eq!(eval(input), None, "{input}");
    }
    assert_eq!(eval(&format!("1/{}", "9".repeat(400))), None);
}

#[test]
fn deeply_nested_input_stops_but_long_flat_sums_still_work() {
    assert_eq!(eval(&format!("{}1+1{}", "(".repeat(500), ")".repeat(500))), None);
    assert_eq!(eval(&"1^".repeat(500)), None);
    assert_eq!(eval(&format!("{}1", "-".repeat(500))), None);
    assert_eq!(eval(&format!("{}1", "1+".repeat(500))), Some(501.0));
}

#[test]
fn exponents_are_part_of_the_number_and_still_need_a_sum() {
    assert_eq!(eval("2.5e-3 * 1000"), Some(2.5));
    assert_eq!(eval("1E+3/4"), Some(250.0));
    for s in ["2e3", "3e + 2", "2e- + 1", "1e999+2", "2e3e4+1"] {
        assert_eq!(eval(s), None, "{s}");
    }
}

#[test]
fn tiny_results_can_be_copied_back_into_a_sum() {
    assert_eq!(shown(1e-12), "1e-12");
    assert_eq!(shown(-1e-12), "-1e-12");
    assert_eq!(eval(&format!("{}*1e12", shown(1e-12))), Some(1.0));
    assert_eq!(shown(1e-10), "0.0000000001");
}

#[test]
fn a_typeset_minus_works_as_a_sign_or_an_operator() {
    assert_eq!(eval("−2×3−4"), Some(-10.0));
    assert_eq!(eval("2^−3"), Some(0.125));
    assert_eq!(eval("1e−3*1000"), Some(1.0));
    assert_eq!(eval("a–b"), None);
}

#[test]
fn positive_signs_work_in_sums_but_do_not_turn_phone_numbers_into_sums() {
    assert_eq!(eval("(+4)×(-3)"), Some(-12.0));
    assert_eq!(eval("2^+3"), Some(8.0));
    assert_eq!(eval("+12345"), None);
    assert_eq!(eval("2+"), None);
}

#[test]
fn parentheses_disambiguate_calendar_dates_and_chained_division() {
    assert_eq!(eval("12/03/24"), None);
    assert_eq!(eval("(12/03)/24"), Some(4.0 / 24.0));
    assert_eq!(eval("-(50%)^2"), Some(-0.25));
    assert_eq!(eval("(-50%)^2"), Some(0.25));
    assert_eq!(eval("2^-2^2"), Some(0.0625));
}
