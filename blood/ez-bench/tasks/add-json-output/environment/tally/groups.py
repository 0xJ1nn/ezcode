import csv
from collections import namedtuple
from decimal import Decimal, InvalidOperation

Group = namedtuple("Group", "name count total")


class BadInput(Exception):
    pass


def group_rows(source, by, column):
    """The groups with their sums, the largest first."""
    reader = csv.DictReader(source)
    for name in (by, column):
        if name not in (reader.fieldnames or []):
            raise BadInput(f"no column named {name}")
    sums = {}
    for row in reader:
        try:
            value = Decimal(row[column])
        except InvalidOperation:
            raise BadInput(f"line {reader.line_num}: {row[column]!r} is not a number")
        count, total = sums.get(row[by], (0, Decimal(0)))
        sums[row[by]] = (count + 1, total + value)
    groups = [Group(name, count, total) for name, (count, total) in sums.items()]
    return sorted(groups, key=lambda group: (-group.total, group.name))
