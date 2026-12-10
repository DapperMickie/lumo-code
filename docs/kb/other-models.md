# Use other models and providers

## Lumo's models

Type `/model` to list the models Lumo offers, with their context size and what they can do.
Switch with `/model <name>`; short names work, for example `/model max` for Lumo Max. Tab
completes the name. To start with a model, run `lumo -m lumo-max`.

To keep a preferred model, add `model` to `~/.lumo/config.json`:

```json
{
  "model": "lumo-max"
}
```

If the file already exists, add the field beside its existing fields.
`--model` overrides `LUMO_MODEL`, which overrides the saved model.
`LUMO_HOME` changes the configuration directory.
The saved model applies to Lumo unless the file also sets a `provider`.
Choosing another provider uses that provider's default model.

Run `lumo models` to discover the selected provider's models.
For scripts, use `lumo models --json` to get a JSON array.
Each entry includes an `id` and any available name, description, context size, capabilities, aliases, and replacement model.
Archived models are excluded.
An empty result is `[]`.
Failures return a nonzero exit status and an error on stderr.

```sh
lumo models --json
lumo models --provider ollama --json
lumo models --json | jq -r '.[].id'
```

Model discovery accepts `--base-url` and `--api-key`.
With a Lumo API key, discovery does not access the keychain or start an interactive session.

`--web-search` lets Lumo search the web during a session. `--reasoning` asks the model to think
before it answers.

## Other providers

Lumo Code works with any service that offers an OpenAI-compatible API. These are built in:

| Provider | Needs |
|---|---|
| `lumo` (default) | your Lumo account |
| `openai` | `OPENAI_API_KEY` |
| `openrouter` | `OPENROUTER_API_KEY` |
| `ollama` | Ollama running on this computer |
| `lmstudio` | LM Studio's server running on this computer |
| `mock` | nothing: a scripted, offline stand-in for trying the interface |

For example:

```sh
lumo --provider ollama -m qwen3
lumo --provider openrouter -m anthropic/claude-sonnet-4
```

`lumo providers` lists them and whether their keys are set. You still need to be signed in to
Lumo to use Lumo Code with other providers, except `mock`.

Requests to other providers aren't U2L-encrypted and sessions go to that provider under its own
privacy terms. Sessions are still saved to your Lumo account, encrypted, unless you use
`--no-sync`.

## Add your own

Add providers, or change the built-in ones, in `~/.lumo/providers.json`:

```json
{
  "providers": {
    "work": {
      "base_url": "https://llm.internal.example/v1",
      "api_key_env": "WORK_LLM_KEY",
      "model": "coder-large",
      "context_window": 262144,
      "headers": { "X-Team": "platform" }
    }
  }
}
```

Then run `lumo --provider work`. For a one-off, `--base-url` and `--api-key` override the
provider's address and key.

`context_window` is optional: how many tokens of prompt plus reply the model holds. Lumo uses it
for compaction and the `ctx` figure in the status line when the server's `/models` doesn't report
a size for the model. Without it, 128k is assumed. `--context-window 32k` overrides it for one
run; **Change when it happens** in the compaction notes has the rest.

`extra_body` is optional: fields added to every request, for settings a provider takes beyond
the standard ones. For example, to set a Claude model's effort through an OpenAI-compatible
endpoint:

```json
{
  "providers": {
    "claude": {
      "base_url": "https://api.anthropic.com/v1",
      "api_key_env": "ANTHROPIC_API_KEY",
      "model": "claude-opus-5-5",
      "extra_body": { "output_config": { "effort": "medium" } }
    }
  }
}
```

Use whatever field and values the provider documents. Fields Lumo Code sets itself (`model`,
`messages`, `stream`, `stream_options`, `tools`, `tool_choice`, and for Lumo `reasoning_effort`
and `lumo`) can't be set this way; Lumo Code reports an error if `extra_body` names one.

## Models without tool calling, and harnesses

Some models don't support tool calls, or were trained on a particular agent's tools. A
**harness** adapts Lumo Code to them:

- `lumo` (default): Lumo's instructions and tools.
- `minimal`: the same tools with a short prompt that describes the setup and sets no rules on
  how to work. Try it with frontier models; smaller ones usually do better with `lumo`.
- `hermes`: the same tools, called in the text of the reply, for models without tool calling.
- `qwen`: Qwen Code's instructions and tool names, for Qwen coding models.

```sh
lumo --provider ollama -m qwen3-coder --harness qwen
```

`lumo harnesses` lists them. A session keeps the harness it started with. You can define your
own in `.lumo/harnesses/<name>.json` or `~/.lumo/harnesses/<name>.json`. Yours win over the
built-ins of the same name. A project's harness can't replace a built-in one or one of yours, is
used only once you've run `lumo trust` on it, and its `prompt_file` must be inside the project. Its
`name`, if it sets one, must match its file name.
