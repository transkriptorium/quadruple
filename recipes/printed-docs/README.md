# printed-docs

Page image in, ALTO 4.4 and illustration descriptions out. This is the pipeline that reads the BNE newspaper collection, written as a recipe graph (`recipe.yaml`) that `archaic-recipes` runs.

```
archaic-recipes check recipes/printed-docs/recipe.yaml --services services.yaml
archaic-recipes run   recipes/printed-docs/recipe.yaml --input <dir of images | BNE parquet shard> --out <dir> --services services.yaml [--usage usage.jsonl] [--only N]
```

Running the recipe needs the environment variable `QWEN_TOKENIZER` set to the Qwen3-VL-8B `tokenizer.json`. Without it every page fails at `read_lines` with "the Qwen tokenizer is needed".

Input is a directory of `.jpg` or `.png` files (page id is the file name without extension) or a parquet shard with the columns `image` (struct with `bytes`), `issue_uuid` and `page`. For a shard the page id is `<theme>__<issue_uuid>__p<NNNN>`, where the theme is the shard name without its `-NNNNN-of-NNNNN` suffix.

Output in `--out`: `<page id>.alto.xml` per page, `descriptions.jsonl` (one record per illustration, in page order) and `summary.json` (pages ok, failed pages with their error, degenerate pages, truncated pages, milliseconds per node). The exit code is 1 when any page failed and 2 on a usage or recipe error.

## Graph

1. `layout` and `pero`: the layout service and the PERO service, both on the page image.
2. `merge` (`alto.merge`) and `v4` (`alto.to_v4`): PERO lines plus layout regions, re-namespaced to ALTO 4.4.
3. `layout_fix` (a Rust transform): relabels, splits gutter-crossing lines and gives orphan lines a block. Its second tier calls the layout service: the `layout` entry of the services file, or `LAYOUT_URL` in the CLI's environment when set (it overrides); with neither, one warning and tier 1 only. The node's `params` override the `layout_fix` parameter keys (unknown keys are rejected).
4. In the shipped driver's order: `read_lines`, `watermark`, `finalise`, `abbr`, `tables` (Rust transforms); then `describe` (a Rust transform: one description call and one lettering call per `Illustration`, flags by the Spanish grounding filter; its node `params` take `model_revision`, `max_len`, `ctx_cap` and `now`, and the research modes are rejected). `tables` sends the Qwen column-count prior to the `vllm` service; its node `params` take `qwen_prior`, `tight`, `t_min_lines`, `quote_middle_frac`, `edge_quote_conf` and `tm_<name>` overrides of the matrix fit (unknown keys, book templates, any grid but the matrix one, the per-cell read and the polynomial dewarp are rejected). It runs the ditto tagging too.
5. `finalise` (after `watermark`): names the text engine in the ALTO header and marks the lines whose text fell back to PERO (`PROCESSINGREFS="proc_pero"`). Its date is the run time in UTC unless the node has `params: {date: ...}`.

`services.example.yaml` maps each service node to a base URL. The `vllm` entry is the OpenAI-compatible model server the Rust transforms call. The model servers (layout and PERO) and `supervise.sh` are in `services/models/`; see Services below.

## Behaviour on odd pages

- A page whose shorter side is below 32 pixels is degenerate: no service is called, the ALTO has an empty page with the real width and height, and the page is listed under `degenerate_pages`.
- A page the services could only decode tolerantly (truncated file) is processed normally and listed under `truncated_pages`; it is not a failure.
- A page whose service call fails is listed under `pages_failed` with the node and the error. The run continues.

## Differences from the shipped driver

- The truncated flag is read from the PERO response only. The shipped driver also reads the layout response, which carries the same flag for the same image.

## Recorded fixtures

The fixtures were recorded with the Python pipeline at tag `oracle-python`; re-recording needs that tree. `crates/archaic-recipes-cli/tests/e2e_recorded.rs` replays the layout and PERO responses and the model server's recorded calls, runs every transform for real, and compares the final ALTO with the recorded one: exactly equal outside table cells, within pinned ceilings inside them, and the descriptions with `seconds` and `generated_at` masked.

## Services

`services.example.yaml` lists three: `layout` (PP-DocLayout), `pero` (PERO-OCR) and `vllm` (an OpenAI-compatible server for Qwen3-VL-8B-Instruct). `layout` and `pero` are the model servers in `services/models/`; `supervise.sh` starts them and vLLM. `layout_service.py` needs no environment but its port; `pero_service.py` needs `PRINTAIC_ROOT` (the model directory is `$PRINTAIC_ROOT/models/pero/...`).

`QWEN_TOKENIZER` is the path of the `tokenizer.json` of Qwen/Qwen3-VL-8B-Instruct, from the model's Hugging Face repository. `read_lines` and `abbr` fail every page without it (the node's `tokenizer` param overrides it).

Settings that were environment variables of the old pass scripts are node `params`; the process environment is ignored.

| Node | Old environment | `params` key |
|---|---|---|
| `read_lines` | `LINE_PROMPT`, `CROP` | not settable, only the default is ported |
| `read_lines` | tokenizer path | `tokenizer` |
| `abbr` | `ABBR_PROMPT_LAYOUT`, `ABBR_SCHEMA` | `prompt_layout`, `schema` (only `r5`) |
| `abbr` | `ABBR_MIN_WC` | `min_wc` |
| `tables` | `TM_<NAME>` | `tm_<name>` |
| `tables` | `T_MIN_LINES`, `QUOTE_MIDDLE_FRAC`, `EDGE_QUOTE_CONF` | `t_min_lines`, `quote_middle_frac`, `edge_quote_conf` |
| `describe` | `DESC_MAX_LEN` | `max_len` |
| `layout_fix` | `layout_fix.params` | the same keys |

Anything else in those passes (book layouts and tables, language-aware prompts, zones, `DESC_WC`, the TATR grid) is rejected as an unknown param.

## Live check

Run on 11 Dec 2026 on the GPU host: shard cultura-00045, first 50 pages (year 1876), archaic-recipes d12f1ab, compared with the shipped ALTO of 4 Dec 2026 (`oracle/run_e2e_gpu_host.sh`, the `compare_shipped` example).

- 50 of 50 pages ok; every bounding box identical; 0 missing and 0 extra lines; mean line CER 0.0002 (limit 0.02).
- TextBlock and TextLine ids differ on 6 of the 50 pages. The cause is traced to PP-DocLayout: on 4 Dec, under GPU load, it answered differently from today for byte-identical images. Today's service is deterministic and gives exactly the regions archaic-recipes used, and layout_fix's synthetic blocks and PERO's region-based id prefixes follow from those regions.
- Conclusion: the recipe reproduces the pipeline when the services give identical answers, as the byte-exact recorded test shows on 12 pages.

Third run, 11 Dec 2026, same shard and pages, with `layout_fix` as the Rust transform (archaic-recipes fcc3967): ids and bounding boxes identical to the run with the Python `layout_fix` on 50 of 50 pages. Text differs only by run-to-run noise of the line reader.

Fourth run, 12 Dec 2026 on the GPU host, the all-Rust recipe (archaic-recipes 4a58ecf) on 50 pages drawn at random (fixed seed) from three already-processed BNE shards (18 + 22 + 10 pages). It used the same layout, PERO and vLLM services as the shipped Python pipeline, at concurrency 1, and was compared with the shipped Python output using the `compare_shipped` example (`cargo run --release -p archaic-recipes-cli --example compare_shipped -- --ours <dir> --shipped <dir|tar.gz> --subset`).

- 50 of 50 pages ok. 6,363 matched lines, 0 missing, 0 extra, mean line CER 0.0020 (limit 0.02); the remainder is the line reader's run-to-run noise. `description_es` records equal in count and content (1 of 1), `ungrounded` flags equal.
- Ids: 0 differences once the watermark suffix is normalised. The shipped batch runner numbers watermark blocks across a whole shard (`_wmN`); the recipe numbers them per page, so a page gets the same ids however it is batched, and the comparison reads `_wm<N>` as `_wm`.
- Bounding boxes identical on all 50 pages except one table line on one page (1 px).
- Table block and cell counts equal on all 50 pages, including the traced seam page. That page differed in the first run; the cause was OpenCV 5.0's rounding in interpolation (exact ties round to even in its uint8 bilinear and nearest-neighbour warps, where 4.x rounded them up), and the production table pass runs OpenCV 5.0.0.93. The Rust port now follows OpenCV 5.0, and the page is a fixture (`fixtures/bne/live`) whose Rust output matches the shipped output byte for byte.
- Qwen tokenizer parity test: 2 passed.
- Wall time: 14.2 s/page at concurrency 1 beside a running production batch. Not comparable to the batched pipeline's throughput.
