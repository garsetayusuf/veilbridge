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
| `Authorization: Basic <base64>` with a real-looking password part | report-only `header:basic-auth` (A3, decoded) |
| `--password`/`--token` flag values | report-only `flag:*` (A3) |
| A 40-char base64 AWS secret within 3 lines or 512 bytes of `AKIA`/`aws_secret_access_key` | report-only `aws-secret-access-key` (A3) |
| `password = "correct horse battery"` (quoted, with spaces) | report-only `keyword:password` (A3) |

## Still passes (the gaps)

| Case | Why | Plan |
| --- | --- | --- |
| `TOKEN=short`, `DB_PASSWORD=hunter2` | Under 12 bytes: not indexable, and the entropy rule needs 16+ | A2 reports keyword assignments of 8+ chars; under 8 stays undetectable |
| `_authToken=abc123def456` in arbitrary text | Only caught when the file is registered (the line's URL prefix is not a config assignment) | A4 auto-registration |
| A low-entropy value with no keyword or context (`the pin is 1234`) | Nothing distinguishes it from ordinary text | Declared unfixable without a model |

Report-only rules (A2/A3) are counted in the daemon and shown by `scan --explain`; nothing is replaced or blocked unless its rule is enforced (A5, below). Measured on the dependency source tree (`/usr/local/cargo/registry/src`, 1233 files, 546,624 lines, 18.4 MB): **0 report-only false positives** after A2 and after A3. The code fixtures (`crates/vb-detect/tests/secret_gaps.rs`) cover each positive and each exclusion (`git SHAs`, UUIDs, lockfile `integrity` digests, `changeme`, `example`, `your_password_here`, `${VAR}`, `$VAR`, `process.env.X`, `os.getenv(...)`, `os.environ[...]`, `<password>`, `****`), and the AWS rule's negatives: never alone, never a 40-char hex git SHA, never beyond both the 3-line and 512-byte windows.

## Enforcement (A5)

A rule is enforced only when it meets the gate: **0 hits on the dependency tree, 0 false positives on the fixtures, and a precision of 1.0** (the target is zero false positives) on a near-miss corpus of realistic non-secrets. A kind that misses stays report-only. No target was lowered.

The near-miss corpus (each line is ordinary text, not a secret): `token_count = total_tokens_value`, `secret_name = "my_secret_label"`, `password_hint = "enter your password"`, `api_key_header = "X-Api-Key"`, `passwd_file = "etc/passwd"`, `veilbridge tool --token page-cursor-123`, `Authorization: Basic dXNlcjpwYXNzd29yZA==`, `token = "deadbeef"`, `password = "changeme123"`, `secret = "my-secret-label"`.

| Rule id | Dependency tree | Fixture positives | Near-miss FPs | Precision | Verdict |
| --- | --- | --- | --- | --- | --- |
| `keyword:password` | 0 | 2 | 1 | 0.67 | report-only |
| `keyword:passwd` | 0 | 1 | 1 | 0.50 | report-only |
| `keyword:secret` | 0 | 1 | 2 | 0.33 | report-only |
| `keyword:token` | 0 | 1 | 2 | 0.33 | report-only |
| `keyword:api_key` | 0 | 1 | 1 | 0.50 | report-only |
| `header:authorization` | 0 | 1 | 1 | 0.50 | report-only |
| `header:basic-auth` | 0 | 1 | 0 | 1.00 | **enforced** |
| `flag:password` | 0 | 2 | 0 | 1.00 | **enforced** |
| `flag:token` | 0 | 1 | 1 | 0.50 | report-only |
| `provider-format:aws-secret-access-key` | 0 | 2 | 0 | 1.00 | **enforced** |

The enforced kinds are replaced by sanitization and block in hooks, the launcher, the gateway and the egress proxy. The rest stay report-only: their dep-tree count is 0 but a realistic near-miss still fires, so the zero-FP target is not proven for them.

The kill switch works without a new release: `VEILBRIDGE_RULES_REPORT_ONLY` is a comma-separated list of rule ids (or `all`) read by the daemon at request time; a disabled rule is report-only again (shown, counted, never replaced or blocked). Verified by `the_kill_switch_disables_rules_one_by_one_or_all` (vb-detect), `enforced_kinds_are_replaced_and_the_kill_switch_makes_them_report_only` (vb-core) and `the_rule_kill_switch_works_from_the_environment` (a daemon started with the variable set, e2e).

## Placeholders and references (never secrets)

`changeme`, `example`, `your_password_here`, `${VAR}`, `$VAR`, `process.env.X`,
`os.getenv(...)`, `os.environ[...]`, `<password>`, `****` - excluded in A2 with a fixture
each.

## Fixture rules

No fixture is a literal secret-shaped string: values are concatenated from parts or
generated at test time, so neither GitHub push protection nor Veilbridge's own hooks flag
them.
