"""The names and the limits of archive_copies.py: python3 scripts/test_archive_copies.py"""
import collections
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from archive_copies import function_of, over


class Names(unittest.TestCase):
    def test_copies_of_a_function_have_one_name(self):
        for shown, name in {
            "core::ptr::drop_in_place$LT$alloc..rc..Rc$LT$app..One$GT$$GT$": "core::ptr::drop_in_place<>",
            "_$LT$app..One$u20$as$u20$core..fmt..Debug$GT$::fmt": "<_ as core::fmt::Debug>::fmt",
            "_$LT$app..Run$LT$A$GT$$u20$as$u20$app..Source$LT$$LT$A$u20$as$u20$app..Animator$GT$..Value$GT$$GT$::subscribe": "<_ as app::Source<>>::subscribe",
            "app::list::_$LT$impl$u20$app..List$LT$T$GT$$GT$::add": "app::list::_<>::add",
            "app::step::_$u7b$$u7b$closure$u7d$$u7d$": "app::step::_{{closure}}",
            "_main": "main",
        }.items():
            self.assertEqual(function_of(shown), name)

    def test_the_newer_form_of_names_gives_the_same(self):
        for older, newer in {
            "core::ptr::drop_in_place$LT$alloc..rc..Rc$LT$app..One$GT$$GT$": "core::ptr::drop_in_place::<alloc::rc::Rc<app::One>>",
            "_$LT$app..One$u20$as$u20$core..fmt..Debug$GT$::fmt": "<app::One as core::fmt::Debug>::fmt",
            "app::list::List$LT$T$GT$::add": "<app::list::List<app::One>>::add::<fn(i32) -> bool, 7>",
            "app::list::sorted": "app::list::sorted::<alloc::vec::Vec<app::One>, <app::One as app::Order>::Key>",
            "app::step::_$u7b$$u7b$closure$u7d$$u7d$::inner": "app::step::<app::One>::{closure#3}::inner",
            "_$LT$F$u20$as$u20$app..Call$LT$A$GT$$GT$::run": "<app::step<app::One>::{closure#0} as app::Call<app::One>>::run::<u8>",
        }.items():
            self.assertEqual(function_of(newer), function_of(older).replace("::_{{", "::{{"))

    def test_an_arrow_ends_no_bracket(self):
        self.assertEqual(function_of("app::call$LT$fn$LP$i32$RP$->bool$GT$::inner"), "app::call<>::inner")


class Limits(unittest.TestCase):
    def test_more_copies_than_the_limit_and_a_name_nothing_has_are_wrong(self):
        count = collections.Counter({"a": 3, "b": 2})
        self.assertEqual(list(over(count, {"a": 3, "b": 2})), [])
        self.assertEqual([line.split(":")[0] for line in over(count, {"a": 2, "b": 2, "c": 9})], ["a", "c"])


if __name__ == "__main__":
    unittest.main()
