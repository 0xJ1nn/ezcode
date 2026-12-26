import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

ROWS = "region,amount\nnorth,10.5\nsouth,3\nnorth,2.25\neast,3\n"


def tally(text, *options):
    with tempfile.TemporaryDirectory() as folder:
        file = pathlib.Path(folder, "sales.csv")
        if text is not None:
            file.write_text(text)
        command = [sys.executable, "-m", "tally", str(file), "--by", "region", "--sum", "amount", *options]
        return subprocess.run(command, capture_output=True, text=True)


class JsonOutput(unittest.TestCase):
    def test_groups_in_the_order_of_the_table(self):
        done = tally(ROWS, "--json")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(
            json.loads(done.stdout),
            [
                {"name": "north", "count": 2, "total": 12.75},
                {"name": "east", "count": 1, "total": 3},
                {"name": "south", "count": 1, "total": 3},
            ],
        )

    def test_top_counts_for_json_too(self):
        self.assertEqual([group["name"] for group in json.loads(tally(ROWS, "--json", "--top", "1").stdout)], ["north"])

    def test_no_rows_are_an_empty_array(self):
        done = tally("region,amount\n", "--json")
        self.assertEqual((done.returncode, json.loads(done.stdout)), (0, []))

    def test_errors_stay_on_stderr(self):
        for text, code in [(None, 1), ("region\nnorth\n", 2), ("region,amount\nnorth,x\n", 2)]:
            done = tally(text, "--json")
            self.assertEqual((done.returncode, done.stdout), (code, ""))
            self.assertTrue(done.stderr.startswith("tally: "))

    def test_the_table_is_as_before(self):
        table = "north      2         12.75\neast       1             3\nsouth      1             3\n"
        self.assertEqual(tally(ROWS).stdout, table)
        self.assertEqual(tally("region,amount\n").stdout, "no rows\n")

    def test_the_readme_describes_it(self):
        self.assertIn("--json", pathlib.Path("README.md").read_text())


unittest.main()
