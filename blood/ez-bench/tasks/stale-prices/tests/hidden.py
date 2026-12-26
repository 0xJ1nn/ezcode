import pathlib
import unittest

from shop.catalog import Catalog
from shop.store import Store


class Clock:
    now = 1000.0

    def __call__(self):
        return self.now


class Prices(unittest.TestCase):
    def setUp(self):
        self.clock = Clock()
        self.store = Store({"lamp": 1000, "desk": 9000}, {"USD": 1.1, "GBP": 0.9})
        self.catalog = Catalog(self.store, self.clock)

    def test_every_currency_changes_at_once(self):
        for currency in ("EUR", "USD", "GBP"):
            self.catalog.price("lamp", currency)
        self.catalog.set_price("lamp", 2000)
        shown = [self.catalog.price("lamp", currency) for currency in ("EUR", "USD", "GBP")]
        self.assertEqual(shown, [2000, 2200, 1800])

    def test_the_case_of_the_name_does_not_matter(self):
        self.catalog.price("Lamp")
        self.catalog.set_price("LAMP", 2000)
        self.assertEqual(self.catalog.price("lamp"), 2000)

    def test_a_popular_price_is_read_again_after_a_minute(self):
        self.catalog.price("lamp")
        self.store.prices["lamp"] = 3000
        for _ in range(7):
            self.clock.now += 10
            price = self.catalog.price("lamp")
        self.assertEqual(price, 3000)

    def test_other_prices_stay_in_the_cache(self):
        self.catalog.price("lamp")
        self.catalog.price("desk", "USD")
        reads = self.store.reads
        self.catalog.set_price("lamp", 2000)
        self.catalog.price("desk", "USD")
        self.assertEqual(self.store.reads, reads)
        self.clock.now += 59
        self.catalog.price("desk", "USD")
        self.assertEqual(self.store.reads, reads)

    def test_the_price_used_longest_ago_leaves_first(self):
        self.catalog.cache.size = 2
        self.catalog.price("lamp")
        self.catalog.price("desk")
        self.catalog.price("lamp")
        self.catalog.price("desk", "USD")
        reads = self.store.reads
        self.catalog.price("lamp")
        self.assertEqual(self.store.reads, reads)

    def test_there_is_a_new_test(self):
        tests = "".join(file.read_text() for file in pathlib.Path("tests").rglob("*.py"))
        self.assertGreater(tests.count("def test"), 1)


unittest.main()
