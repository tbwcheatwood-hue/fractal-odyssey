# AI Fractal Lab

The AI Fractal Lab is an optional, local-first tool that invents a new fractal from a text prompt. It asks a local LM Studio, llama.cpp or Ollama model for a bounded genome or a WGSL distance estimator. Then it validates the result and probes it on the GPU before you choose to apply it. Without a model you can still use the offline examples, the built-in gallery, the manual code editor and saved worlds.

## Safety

- The default endpoint is loopback only. Remote LAN, HTTPS and cloud endpoints need the explicit **Allow LAN, HTTPS and cloud endpoints** check.
- The API key stays in memory. It is not saved in project files, share files, drafts or the request log. Error text that echoes the key is redacted before it enters the log.
- Failed candidates never replace the active viewport pipeline.
- A generated result waits as a proposal. The viewport changes only after **Apply Proposal**.

## Lab workflow

- **Invent:** prompt, optional style preset, style guidance, negative guidance, creation mode (genome or custom WGSL), 2D flag for custom WGSL, and a priority selector.
- **Batch:** set Batch to 1–4 for Invent. Each candidate must pass the probe. The batch contact sheet lets you apply any candidate.
- **Mutate:** change the active AI fractal with a short directive.
- **Remix A + B:** combine two saved AI worlds with a text prompt.
- **Visual Critique (VLM):** capture one viewport image and ask a vision model to fix artifacts. Needs a VLM endpoint.
- **Current vs Proposed:** compare the active and proposed worlds, then apply or discard.
- **Failed attempts:** recent failures are added to the next prompt so the model can avoid repeats.
- **Request telemetry:** local counts of requests, failures, retries, last request time and probe pass rate.
- **Offline AI gallery:** eight built-in worlds that need no model and no network.
- **Saved AI worlds:** search by name, tag, prompt or model; filter favorites; load a saved world; add or remove tags.
- **World actions:** save as a world, revert, export or import a share file, and **Reproduce Saved Spec**.

## Provenance and reproduction

Each generated spec records the model label that made it (`model`), the original prompt, parent IDs, tags and a favorite flag. These fields travel with the share file and saved worlds. Endpoint-like labels and key-like text are dropped during cleanup. Built-in worlds use the model label `built-in`.

**Reproduce Saved Spec** applies the exact resolved spec again and resets dynamic sliders to their defaults. The prompt and model stay as notes only. This gives the same result every time and needs no model call.

## Share files

**Export AI File** writes a sanitized `AiFractalSpec` JSON file with prompt, model label, tags, genome or WGSL code, palette and camera. **Import AI File** accepts that share file or a saved `ai_*.json` world file. Keys are never stored.

## Crash recovery

The Lab writes `ai_lab_draft.json` under the data folder (or `FRACTAL_ODYSSEY_HOME`). It holds the prompt draft, guidance, custom style presets, pending proposal and batch results. It never holds the endpoint, API key or other secret. On the next start the app restores the draft and shows a toast.

**Clear draft** removes the saved prompt and pending proposals.

## Evaluation and tests

Run the optional real-model evaluation against a local endpoint. It uses the same prompts, retry loop, WGSL checks and real GPU probe as the app, and prints the valid rate, repair count and probe pass rate:

```bash
cargo run --release --example ai_eval -- --base http://127.0.0.1:1234/v1 --model qwen2.5
```

`tests/ai_fractal_tests.rs` covers parsing, repair, genome packing, sandbox, probe math, persistence and provenance without a GPU. `tests/ai_https.rs` covers HTTPS, custom CA, connection test results and log redaction. `tests/visual_regression.rs` renders fixed worlds and probes all built-in AI worlds on a real GPU when one is available; it skips with a message when no adapter exists.

## Automated modal screenshots

`tests` cover the modal code headlessly. For real screenshots, open both AI modals with sample state, save images and exit:

```bash
./target/release/fractal-odyssey --ai-modal-tour /tmp/fo-ai-tour
```

This writes `ai_director.png` and `ai_lab.png`. It sends no model request. It needs a graphical session.

## Mock model server

For demos without a real model, run the clearly labelled canned server:

```bash
cargo run --example mock_model_server -- 11434
```

It returns fixed replies only. Use `http://127.0.0.1:11434` for Ollama or `http://127.0.0.1:11434/v1` for LM Studio.

## Update the local install

In a source checkout:

```bash
./scripts/update_local.sh
```

The script runs `git pull --ff-only`, builds the release binary and installs into `~/.local` through `packaging/install.sh`. Network is needed only for `git pull`. The Settings **About** section shows the app version, a release link (optional, needs network) and this command.
