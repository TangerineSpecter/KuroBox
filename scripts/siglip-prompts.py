"""Generate tokenizer inputs for siglip-prompts.swift (tokenizers 1.0)."""
import json
import sys
from pathlib import Path
from tokenizers import Tokenizer

tokenizer = Tokenizer.from_file(sys.argv[1]).compile()
labels = json.loads(Path("src/types/siglip.json").read_text())
tokens = {key: list(tokenizer.encode(prompt.lower()).ids)
          for key, (_, prompt) in labels.items()}
assert all(len(row) == 64 and row.count(1) == 1 and 2 not in row
           for row in tokens.values())
json.dump(tokens, sys.stdout)
