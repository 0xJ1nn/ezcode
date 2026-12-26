import unittest

from shop.catalog import Catalog
from shop.page import product_line
from shop.store import Store


class CatalogTest(unittest.TestCase):
    def test_a_new_price_shows_at_once(self):
        catalog = Catalog(Store({"lamp": 1999}, {"USD": 1.1}))
        self.assertEqual(product_line(catalog, "lamp"), "Lamp  19.99 EUR")
        catalog.set_price("lamp", 1499)
        self.assertEqual(product_line(catalog, "lamp"), "Lamp  14.99 EUR")


if __name__ == "__main__":
    unittest.main()
