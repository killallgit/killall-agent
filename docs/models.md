# Models to use and test

| Model | Use | Access | API price per 1M tokens (input / output) | Works with `killall-agent` |
|---|---|---|---|---|
| `openai-codex/gpt-6.2-sol` | Regular work; Pi default | Codex login in Pi | $2.00 / $10.00 | No |
| `openai-codex/gpt-6.1-sol` | Comparison with 6.2 | Codex login in Pi | $2.00 / $10.00 | No |
| `strata/qwen3.8-flash-next-q2_0` | `configs/basic-agent.yaml` default | `strata` provider | Not recorded | Yes |
| `gpt-6.3-astra` | Candidate for hard problems | Not set up | $8.00 / $40.00 | Not set up |
| `gpt-6.1-terra` | Candidate cheaper model | Not set up | $1.00 / $5.00 | Not set up |
| `gpt-6-luna` | Candidate for smoke tests | Not set up | $0.10 / $0.50 | Not set up |

`killall-agent` reads providers only from `~/.pi/agent/models.json`, so it cannot
use Pi's Codex login. To use an OpenAI model with it, add an OpenAI API key
provider there with the `openai-responses` API.

Prices are [OpenAI's Standard API rates](https://developers.openai.com/api/docs/pricing)
for requests up to 272K input tokens, as of 2026-12-19. A Codex subscription is
limited by usage instead of billed per token.
