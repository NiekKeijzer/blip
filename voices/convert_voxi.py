"""Make Voxi's weights loadable by Kokoro. `mise run voxi` runs this inside the Kokoro server image.

Voxi was saved by a newer PyTorch, which names some weights differently. Kokoro does not report names it
does not recognise: it leaves those weights random, and the voice becomes a high-pitched whine.
"""

import os
import sys

import torch
from kokoro import KModel

source, target = sys.argv[1:]
NAMES = {"parametrizations.weight.original0": "weight_g", "parametrizations.weight.original1": "weight_v"}


def rename(name):
    for new, old in NAMES.items():
        name = name.replace(new, old)
    return name.removeprefix("module.")


parts = torch.load(source, map_location="cpu", weights_only=True)
parts = {part: {rename(name): weight for name, weight in weights.items()} for part, weights in parts.items()}
torch.save(parts, target + ".part")

# Stop here if Kokoro would still ignore or miss a weight. The ".norm." ones are missing from Kokoro's own
# file as well; it uses their defaults.
model = KModel(repo_id="hexgrad/Kokoro-82M", config="/app/api/src/models/v1_0/config.json", model=target + ".part")
for part, weights in parts.items():
    result = getattr(model, part).load_state_dict(weights, strict=False)
    wrong = result.unexpected_keys + [name for name in result.missing_keys if ".norm." not in name]
    if wrong:
        sys.exit(f"Kokoro does not recognise these weights in {part}: {wrong}")
os.replace(target + ".part", target)
print("Voxi is ready.")
