# Connect hyperjam

Status: Draft · Spec: 032 · Issue: none · Builds on [spec 023](../023-mcp-server/spec.md)

## Problem

wav0 Studio can already be controlled by AI apps over MCP (spec 023), but connecting one takes
four steps: turn on Settings › General › Let AI apps control wav0 Studio, press Copy setup, paste
the config into the AI app, then answer "Allow …?" the first time it makes a call. For a
hyperjam, which op0 ships as the agent people work with, that is friction at exactly the moment
someone wants to see it make music. The relay also introduces itself with whatever name the MCP
client puts in `initialize`, so the app cannot recognise a hyperjam reliably.

## Behaviour

1. Settings › General › Assistant shows a **Connect hyperjam** button on the "Let AI apps control
   wav0 Studio" row, next to Copy setup.
2. Pressing it turns the AI-apps server on (if it was off), adds `hyperjam` to the apps allowed to
   change projects (so a hyperjam is never asked "Allow?"), and copies the hyperjam setup to the
   clipboard. The button reads "Copied" afterwards and the status bar says to paste the setup into
   the hyperjam's MCP servers. Pressing it again changes nothing more.
3. The hyperjam setup is the same stdio relay config as Copy setup, under the key `wav0-studio`,
   with `--client hyperjam` added:
   `{"mcpServers":{"wav0-studio":{"command":"<app executable>","args":["mcp","--client","hyperjam"]}}}`
4. A relay started with `--client <name>` sends that name in its hello (`{"secret","client"}`) and
   with every call, whatever name the MCP client gives in `initialize`. Without `--client`, the
   name still comes from `initialize` (spec 023).
5. Once a hyperjam has made a call, the line under the switch reads "On. hyperjam connected."
6. Turning Let AI apps control wav0 Studio off still forgets every allowed app, hyperjam
   included; Connect hyperjam allows it again.

## Requirements

- R1. Connect hyperjam must turn the server on, allow `hyperjam` exactly once in the saved
  preferences (`ai_apps_allowed`), and copy the hyperjam setup.
- R2. The hyperjam setup must start the relay with `mcp --client hyperjam` under the key
  `wav0-studio`, with the same executable as Copy setup.
- R3. A relay started with `--client <name>` must use that name (cleaned like an `initialize`
  name: no control characters, at most 60 characters) for every call, and ignore the name in
  `initialize`. A blank or missing value must fall back to spec 023's behaviour.
- R4. Calls from `hyperjam` must be answered without the "Allow?" dialog once it is allowed.
- R5. The status line must read "hyperjam connected" when the last client was `hyperjam`.
- R6. Nothing about the server's exposure changes: loopback only (127.0.0.1), the same
  per-install secret in the 0600 discovery file, no new listener and no remote access.

## Acceptance checks

- A1 (R1, R4, R5): `mcp::tests::connect_hyperjam_turns_the_server_on_and_allows_hyperjam_without_asking`.
- A2 (R2): `mcp::tests::the_hyperjam_snippet_starts_the_relay_as_hyperjam`.
- A3 (R3): `mcp::tests::a_pinned_client_name_survives_initialize`.
- A4 (R6): the existing spec 023 server tests still pass unchanged (wrong secret refused, bounds).
- A5: Settings search for "hyperjam" highlights the AI apps row that holds the button (`settings_search` keywords).

## Out of scope

- Any network or remote access to wav0 Studio; a hyperjam on another machine still needs its own
  local relay.
- Discovering or configuring a hyperjam automatically; the user pastes the setup.
- Telling a real hyperjam apart from another local program that passes `--client hyperjam`: any
  program that can read this user's discovery file could already connect (spec 023), and
  allowing a name only skips the "Allow?" question.

## Open questions

- Should Connect hyperjam write the config into a hyperjam's settings file directly once its
  location is fixed?
