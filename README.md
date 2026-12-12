# archaic-recipes

Open recipe runner for document processing. A recipe is a versioned graph of steps (calls to processing services and models, built-in Rust transforms, and later sandboxed WebAssembly plug-ins) that turns page images into structured output such as ALTO 4.4. The runner executes a recipe standalone on your own machines; the same recipe also runs metered behind tS's hosted gateway.

The first recipe is `printed-docs`: layout analysis, PERO-OCR lines, Qwen3-VL line reading, tables, figure descriptions, ALTO assembly.

Status: v0.3.0.

## Install

You need a Rust toolchain (edition 2024). The recipe needs no Python: every pass after the PERO call is a Rust transform. `read_lines`, `abbr`, `tables` and `describe` call the `vllm` service, and `read_lines` and `abbr` also need the model's `tokenizer.json` (`QWEN_TOKENIZER`).

```
cargo install --git https://github.com/transkriptorium/archaic-recipes archaic-recipes-cli
```

The services it calls are model servers: vLLM serving Qwen3-VL-8B-Instruct, PERO and PP-DocLayout. The PERO and layout servers and `supervise.sh` live in `services/models/`; they are the only Python in the repository, because they wrap models, not passes. `services/models/pyproject.toml` names their environment.

## Quick start

There is no user-facing mock mode. The recorded quick start is the end-to-end test: it starts mock services, replays the recorded responses for the twelve fixture pages in `fixtures/bne` and compares the ALTO with the recorded final output.

```
cargo test -p archaic-recipes-cli --test e2e_recorded
```

To run for real, start the services (layout, PERO and vLLM), copy `recipes/printed-docs/services.example.yaml` to `services.yaml`, fix the URLs, then:

```
archaic-recipes check recipes/printed-docs/recipe.yaml --services services.yaml
archaic-recipes run recipes/printed-docs/recipe.yaml --input <dir of images> --out out --services services.yaml
```

A run has no overall time limit, but each service call does: 600 s by default (`--timeout-secs`, or `timeout_secs` on a recipe node). A call that times out is retried like any transient failure, up to the node's `retries`.

A run interrupted with Ctrl-C keeps the pages already written but writes no `summary.json`.

Fixture images: Imágenes procedentes de los fondos de la Biblioteca Nacional de España, CC BY 4.0.

## Standalone vs hosted

Standalone: you run the services on your own machines and call `archaic-recipes run` with your `services.yaml`. Nothing leaves your network.

Hosted: archaic-gateway (to come) runs recipes as a hosted service. Its companion archaic-deploy (to come) starts the model servers a recipe needs.

## Licence

archaic-recipes is licensed under the PolyForm Noncommercial License 1.0.0; see LICENSE.md.

- Non-commercial use is free: research, the non-commercial work of archives and libraries, and personal use.
- Any commercial use needs a commercial licence from Transkriptorium. That includes offering services built on it and building competing products.
- Versions up to and including 0.1.0 were released under FSL-1.1-Apache-2.0 and keep that licence.

ALTO 4.4 schema (`xsd/alto-4-4.xsd`) from the Library of Congress: <https://www.loc.gov/standards/alto/v4/alto-4-4.xsd>

XLink schema (`xsd/xlink.xsd`) from the W3C: <https://www.w3.org/XML/2008/06/xlink.xsd>

## Output

`alto.merge` and `alto.to_v4` emit ALTO 4.4 as specified in [docs/ALTO_SPEC.md](docs/ALTO_SPEC.md). It validates against `xsd/alto-4-4.xsd` with one deliberate extension: `TYPE` on `<TextBlock>`. The same label is also given in schema-valid form through `TAGREFS` to a `<LayoutTag>`; tests assert both.
