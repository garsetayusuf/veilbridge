# Secret detection audit (A0)

What `vb-detect` catches today and what still passes, with the fixtures that pin it:
`crates/vb-detect/tests/secret_gaps.rs`. A gap that starts being detected means the gap
was closed: flip its assertion and this list.

## Caught

| Case | Detector |
| --- | --- |
| `AKIA` + 16 uppercase/digits | `aws-access-key-id` |
| `ghp_`/`github_pat_`/`gho_`/... | `github-token`, `github-fine-grained-pat` |
| `xox[baprs]-` | `slack-token` |
| `sk_live_`/`rk_live_`/`pk_live_` | `stripe-key`, `stripe-publishable-key` |
| `sk-ant-` | `anthropic-key` |
| `sk-proj-`/`sk-svcacct-`/`sk-admin-`/`sk-` | `openai-key` (entropy floor) |
| `AIza` + 35 | `google-api-key` |
| BEGIN/END private key block | `private-key-block` |
| `scheme://user:password@host` | `connection-string-password` |
| `eyJ...eyJ...` | `jwt` |
| `glpat-`, `npm_`, `pypi-`, `hf_`, `SG.`, Slack webhook URL, `dapi` | the 0.7.0 formats |
| High-entropy value assigned to `key/token/secret/password/...` in config style | `high-entropy-near-keyword` |
| A known value in any indexed encoding (base64 alignments, hex, URL, JSON, truncated, split) | known-value matching |
| A provider key split over adjacent string literals | joined-literal matching |
| Keyword assignments (`password`, `passwd`, `secret`, `token`, `api_key`) of 8+ chars in `.env`/JSON/YAML/TOML style, `Authorization:`/`Bearer` header values | report-only keyword and header rules (A2) |

## Still passes (the gaps)

| Case | Why | Plan |
| --- | --- | --- |
| `Authorization: Basic <base64 user:pass>` | Basic headers are never decoded; A2 reports the header value report-only | A3: decode and check the pair |
| `curl --password hunter2` | A flag is not a keyword assignment | A3: flag values |
| A bare 40-char AWS secret access key | No format of its own | A3: proximity to `AKIA`/`aws_secret_access_key` only |
| `password = "correct horse battery"` | The keyword value class has no spaces | A2/A3: quoted values with spaces after a password key |
| `TOKEN=short`, `DB_PASSWORD=hunter2` | Under 12 bytes: not indexable, and the entropy rule needs 16+ | A2: keyword assignment with 8+ chars, report-only first |
| `_authToken=abc123def456` in arbitrary text | Only caught when the file is registered (the line's URL prefix is not a config assignment) | A4 auto-registration |

Report-only rules (A2) are counted in the daemon and shown by `scan --explain`; nothing is replaced or blocked. Measured on the dependency source tree (`/usr/local/cargo/registry/src`, 1233 files, 546,624 lines, 18.4 MB): **0 report-only false positives**. The code fixtures cover each positive and each exclusion (`git SHAs`, UUIDs, lockfile `integrity` digests, `changeme`, `example`, `your_password_here`, `${VAR}`, `$VAR`, `process.env.X`, `os.getenv(...)`, `os.environ[...]`, `<password>`, `****`).
| A low-entropy value with no keyword or context (`the pin is 1234`) | Nothing distinguishes it from ordinary text | Declared unfixable without a model |

## Placeholders and references (never secrets)

`changeme`, `example`, `your_password_here`, `${VAR}`, `$VAR`, `process.env.X`,
`os.getenv(...)`, `os.environ[...]`, `<password>`, `****` - excluded in A2 with a fixture
each.

## Fixture rules

No fixture is a literal secret-shaped string: values are concatenated from parts or
generated at test time, so neither GitHub push protection nor Veilbridge's own hooks flag
them.
