# tally

Groups the rows of a CSV file and adds up one column.

    python3 -m tally sales.csv --by region --sum amount

| Option | Meaning |
|---|---|
| `--by COLUMN` | The column to group by |
| `--sum COLUMN` | The column to add up |
| `--top N` | Only the N largest groups |
| `--json` | A JSON array with the `name`, `count` and `total` of each group |

Exit codes: 0 when it worked, 1 when the file cannot be read, 2 when a column is missing or a value is not a number.
