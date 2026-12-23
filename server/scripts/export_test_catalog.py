"""Build the offline JSON Lines catalog from the public MongoDB test seed."""
import json
from pathlib import Path


def number(obj):
    if len(obj) == 1:
        if "$numberInt" in obj:
            return int(obj["$numberInt"])
        if "$numberLong" in obj:
            return int(obj["$numberLong"])
        if "$numberDouble" in obj:
            return float(obj["$numberDouble"])
    return obj


def main():
    root = Path(__file__).resolve().parents[1]
    output = root / "target" / "test-catalog"
    source = root / "test-data" / "game.ejson"
    tables = json.loads(source.read_text(encoding="utf-8"), object_hook=number)
    output.mkdir(parents=True, exist_ok=True)
    for table in tables:
        name = table["name"]
        if not name.isidentifier():
            raise ValueError("Invalid collection name")
        if name in ("accounts", "players", "drop_rules", "mob_farm_rules"):
            continue
        with (output / (name + ".json")).open("w", encoding="utf-8", newline="\n") as f:
            for row in table["documents"]:
                meta = row.pop("_nro_import", None)
                if meta is not None:
                    if meta["had_id"]:
                        row["_id"] = meta["original_id"]
                    else:
                        row.pop("_id", None)
                f.write(json.dumps(row, ensure_ascii=False, separators=(",", ":")) + "\n")
    print(output)


if __name__ == "__main__":
    main()
