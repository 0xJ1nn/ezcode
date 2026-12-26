import argparse
import json
import sys

from tally.groups import BadInput, group_rows
from tally.table import render_table


def main(argv):
    parser = argparse.ArgumentParser(prog="tally")
    parser.add_argument("file")
    parser.add_argument("--by", required=True, metavar="COLUMN")
    parser.add_argument("--sum", required=True, metavar="COLUMN")
    parser.add_argument("--top", type=int, metavar="N")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)
    try:
        with open(args.file, newline="") as source:
            groups = group_rows(source, args.by, args.sum)
    except OSError as error:
        print(f"tally: {error.strerror}: {args.file}", file=sys.stderr)
        return 1
    except BadInput as error:
        print(f"tally: {error}", file=sys.stderr)
        return 2
    if args.top is not None:
        groups = groups[: args.top]
    if args.json:
        print(json.dumps([{**group._asdict(), "total": float(group.total)} for group in groups]))
        return 0
    if not groups:
        print("no rows")
        return 0
    print(render_table(groups))
    return 0
