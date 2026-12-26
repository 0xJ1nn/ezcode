def product_line(catalog, product, currency="EUR"):
    cents = catalog.price(product, currency)
    return f"{product.title()}  {cents // 100}.{cents % 100:02d} {currency}"
