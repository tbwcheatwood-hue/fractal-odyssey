# AI Director (local-first)

The AI Director is an optional artistic assistant inside **More → AI Director**. It never generates geometry: the deterministic fractal engine evaluates everything. The AI proposes bounded scene changes, the app validates and clamps them, and nothing changes until you press **Apply proposal**. All rendering and persistence work without any AI server.

## Local endpoints and providers

| Provider | Default base | Model discovery | Chat |
|---|---|---|---|
| **LM Studio / OpenAI-compatible** (also llama.cpp server) | `http://127.0.0.1:1234/v1` | `GET {base}/v1/models` | `POST {base}/v1/chat/completions` |
| **Ollama** (native) | `http://127.0.0.1:11434` | `GET /api/tags` (falls back to `/v1/models`) | `POST /api/chat` |

- The base URL is editable in the AI panel; a bare host like `http://127.0.0.1:8080` is normalised to `.../v1` for OpenAI-compatible calls. Ollama strips a pasted `/v1` suffix to reach the native `/api/tags` and `/api/chat` paths.
- Model discovery tolerates OpenAI `{data:[{id}]}`, Ollama `{models:[{name}]}` / `{model}`, llama.cpp variants and plain string arrays, de-duplicating names.
- **Timeout** is configurable per request (UI 5–300 s, backend clamp 1–600 s via `clamp_timeout_s`).
- **API key** is optional and sent only as `Authorization: Bearer ...` when non-empty. CR/LF characters are stripped before the header is built. Local endpoints never require a key.
- Networking is a small dependency-free HTTP/1.1 client (supporting `Content-Length` and chunked responses) with no TLS stack.
- **Security:** only plain `http://` loopback endpoints are allowed (`localhost`, `127.0.0.1`, `::1`). HTTPS and non-loopback hosts are rejected before connecting, so proposals and images cannot be sent to a remote service by accident. There is no cloud fallback.

## Tasks

| Task | What the model is asked to return |
|---|---|
| **Suggest a color palette** | Six RGB triples (dark → mid → light → accent) and optional harmonising complete lighting object. |
| **Suggest a lighting mood** | A complete lighting object (all fields, finite). |
| **Suggest bounded fractal parameters** | Bounded fractal parameter changes (and optional scene patch). |
| **Name and describe this world** | Short name and description. |
| **Propose a camera journey** | Bounded keyframes relative to the current camera; validated, installed on the timeline in Cinematic mode. |
| **Explain the mathematics** | Plain-text explanation; does not mutate the scene. |

## Strict JSON patch output

For every non-Explain task the system prompt requires **one strict JSON object**, with no markdown fences, no prose around it and no unknown keys.

- Top-level keys: `summary`, `explanation`, `name`, `description`, `palette`, `material`, `lighting`, `fractal`, `camera`, `keyframes`, and `scene_patch` (alias `scene`).
- Allowed `scene_patch` keys: `name`, `description`, `formula`, `fractal`, `material`, `lighting`, `camera`, `render`, `palette`, `palette_name`, `palette_offset`. Unknown keys are rejected (`deny_unknown_fields`).
- Complex nested objects (fractal, material, lighting, camera, render) must be complete when supplied: the model is told to copy unchanged fields from the current scene. Omitted top-level fields keep the current scene values.
- Every numeric value is finite-checked (`NaN`/`inf` rejected) and clamped to the documented schema ranges before use:
  - `formula`: one of the 13 `FormulaId` values.
  - `fractal`: power 2–16, scale 0.5–4, fold 0.05–3, bailout 1.5–64, offset −2–2, rotation −180–180°, twist −2–2, symmetry 0–12, repeat 0 (kept 0 unless asked), blend 0–1, iterations 3D 4–20, `zoom_2d` −2–32, DE scale 0.3–2.5.
  - `palette`: exactly 6 RGB triples, each component 0–1.5.
  - `material`: albedo/emission 0–2, metallic/reflectance/glass/iridescence 0–1, roughness 0.04–1, emission strength 0–8.
  - `lighting`: intensities 0–8, exposure 0.1–5, fog density 0–1, fog colour 0–2, all fields finite.
  - `camera`: position finite, yaw/pitch/roll finite, pitch −89–89, FOV 20–110, focus distance 0.05–100.
- On success the proposal contains a complete validated `scene_patch: Option<ScenePreset>` for non-Explain/non-Journey tasks. On any malformed field, wrong palette length, unknown key or non-finite value, the **entire** output is rejected with a readable error and no partial mutation occurs.
- Nothing is applied automatically. **Apply proposal** dispatches one atomic undoable `AppCommand::ApplyScenePatch` (and keeps the existing AI undo snapshot); **Discard** clears the preview; **Undo last AI change** restores the scene before the proposal (journeys included).

The app's proposal parser rejects malformed answers without panicking. The error messages are actionable: for example, a wrong palette length says "Proposal rejected: palette must have 6 colors, got N." and a schema mismatch names the strict-schema failure and shows a bounded snippet of the raw answer.

## Optional VLM (vision) feedback

Toggle **Vision feedback → Attach a viewport image (VLM)** in the AI panel (available for non-Explain, non-Journey tasks).

1. The app requests a viewport screenshot with the egui screenshot command, intercepts the `Screenshot` event, reads the RGBA pixels and waits up to ~600 frames before timing out with a clear error.
2. `ai::encode_vision_png` downscales the image so its width is at most **768 px** (aspect preserved, triangle filter) and encodes it as PNG using the `image` crate.
3. For OpenAI-compatible providers the user message becomes a multimodal content array: `[{"type":"text","text":...},{"type":"image_url","image_url":{"url":"data:image/png;base64,..."}}]`. For Ollama the user message gets `images: ["<base64 PNG>"]`.
4. The prompt adds: "A viewport screenshot is attached. Critique what you see (lighting, framing, geometry) and refine the proposal accordingly."

The screenshot is only attached when the toggle is on. If capture fails, the request is not sent and an error is shown instead. Images are never written to disk or uploaded anywhere except the configured loopback endpoint.

**Verification status:** `encode_vision_png`, base64/data URL helpers, multimodal body construction for both providers, and invalid-image errors are covered by tests (`ai.rs` unit tests and `tests/ai_local.rs`). The screenshot interception path compiles and is wired in `state/runtime_glue.rs`, but VLM capture was **not exercised in a live GUI window** during the refactor. Treat VLM as implemented but requiring a real-window check before relying on it.

## UI controls

In **More → AI Director**:

- Provider selector (LM Studio / OpenAI-compatible or Ollama).
- Base URL text field (`http://127.0.0.1:1234/v1` hint).
- **Refresh models** → fills the model combo and status line.
- Model text field + model dropdown.
- API key (password field; optional) and timeout (seconds).
- Vision feedback checkbox.
- Task selector and **Ask / Analyze** button. The panel shows status/errors; requests run on a worker thread and never block rendering.
- Proposal preview (summary, explanation, palette/material/lighting/fractal/camera/journey values) with **Apply proposal**, **Discard**, and **Undo last AI change**.

AI settings (base URL, model, key) are transient app state, not written to `project.json`. They reset on restart.

## Tests and what is verified

Unit tests in `src/ai.rs` and integration tests in `tests/ai_local.rs` use a loopback mock HTTP server and do not touch the network:

- strict `scene_patch` clamping (power 9999 → ≤16, negative scale → ≥0.5, palette values → ≤1.5, palette offset → ±64) and name/description application;
- palette clamping and out-of-range rejection;
- malformed outputs rejected atomically: non-JSON text, unknown top-level key, unknown `scene_patch` key, wrong palette length, HTTP 400 provider error;
- optional Bearer API key header; no `Authorization` header when the key is empty;
- OpenAI `/v1/models` and native Ollama `/api/tags` discovery, fallback, parser shapes, de-duplication;
- loopback-only enforcement: `https://`, remote LAN IP, remote hostname and malformed URL are rejected before connecting;
- timeout clamping (0 → 1, huge → 600);
- VLM downscale (1600×800 → 768×384), PNG signature, small-image preservation, invalid buffers, base64 round-trip, OpenAI multimodal body and Ollama `images` body, plain-string body when no image is attached.

Historic runtime check: with LM Studio listening on `127.0.0.1:1234` but no model loaded, the panel surfaced the server's HTTP 400 ("No models loaded…") without crashing.

**Not verified end-to-end:** a complete proposal round-trip against a real loaded local model (LM Studio, Ollama or llama.cpp) and the live VLM screenshot path. Those need a human run with a local server. No new crates or cloud services were added; the client uses only `std` networking plus the existing `serde_json`, `base64` and `image` crates.
