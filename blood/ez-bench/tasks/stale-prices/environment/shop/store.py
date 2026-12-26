class Store:
    """Stands for the database: prices in cents, and what a currency is worth."""

    def __init__(self, prices, rates):
        self.prices = dict(prices)
        self.rates = {"EUR": 1.0, **rates}
        self.reads = 0

    def read_price(self, product):
        self.reads += 1
        return self.prices[product]

    def write_price(self, product, cents):
        self.prices[product] = cents
