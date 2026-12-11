"""Read bounded declared-target references from the private method-site index."""
from __future__ import annotations

import argparse
import gzip
import json
from pathlib import Path


def main() -> None:
    root = Path(__file__).resolve().parents[2]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--graph", type=Path, default=root / "local/coverage/method-sites.json.gz")
    parser.add_argument("--owner", required=True, help="Exact slash-separated class name")
    parser.add_argument("--method", required=True)
    parser.add_argument("--descriptor", help="Optional exact JVM method descriptor")
    parser.add_argument("--incoming", action="store_true", help="Show symbolic incoming sites; virtual dispatch remains unresolved")
    parser.add_argument("--limit", type=int, default=50)
    args = parser.parse_args()
    with gzip.open(args.graph, "rt", encoding="utf-8") as source:
        graph = json.load(source)
    records = []
    for cls in graph["classes"]:
        for method in cls["methods"]:
            if args.incoming:
                calls = [call for call in method["calls"] if call.get("owner") == args.owner and call["name"] == args.method and (not args.descriptor or call["descriptor"] == args.descriptor)]
                if calls:
                    records.append({"caller": cls["name"], "method": method["name"], "descriptor": method["descriptor"], "sites": calls})
            elif cls["name"] == args.owner and method["name"] == args.method and (not args.descriptor or method["descriptor"] == args.descriptor):
                records.append({"owner": cls["name"], **method})
    print(json.dumps({"sourceJarSha256": graph["sourceJarSha256"], "scope": "symbolic sites, not proven runtime dispatch", "matchingMethods": len(records), "truncated": len(records) > args.limit, "records": records[:args.limit]}, indent=2))


if __name__ == "__main__": main()
