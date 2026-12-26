from shop.cache import Cache


class Catalog:
    def __init__(self, store, clock=None):
        options = {"clock": clock} if clock else {}
        self.store = store
        self.cache = Cache(seconds=60, size=1000, **options)

    def price(self, product, currency="EUR"):
        """The price in cents of `currency`."""
        key = f"{product.lower()}:{currency}"
        cents = self.cache.get(key)
        if cents is None:
            cents = round(self.store.read_price(product.lower()) * self.store.rates[currency])
            self.cache.put(key, cents)
        return cents

    def set_price(self, product, cents):
        self.store.write_price(product.lower(), cents)
        for currency in self.store.rates:
            self.cache.drop(f"{product.lower()}:{currency}")
