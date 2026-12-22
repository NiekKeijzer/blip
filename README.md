# Blip

[![ci](https://img.shields.io/github/actions/workflow/status/NiekKeijzer/blip/checks.yml?branch=main&label=ci&style=for-the-badge&logo=githubactions&labelColor=24292f)](https://github.com/NiekKeijzer/blip/actions/workflows/checks.yml)
[![docker](https://img.shields.io/docker/v/niekkeijzer/blip-brain?sort=semver&label=docker&style=for-the-badge&logo=docker&labelColor=24292f)](https://hub.docker.com/r/niekkeijzer/blip-brain)
[![size](https://img.shields.io/docker/image-size/niekkeijzer/blip-brain?sort=semver&label=size&style=for-the-badge&logo=docker&labelColor=24292f)](https://hub.docker.com/r/niekkeijzer/blip-brain)
[![rust](https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2FNiekKeijzer%2Fblip%2Fmain%2Fmise.toml&query=%24.tools.rust.version&label=rust&style=for-the-badge&logo=rust&labelColor=24292f)](mise.toml)
[![license](https://img.shields.io/github/license/NiekKeijzer/blip?label=license&style=for-the-badge&labelColor=24292f)](LICENSE)
[![AI:X I curate](https://img.shields.io/badge/-I%20curate-grey?style=for-the-badge&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAxMDAwIDEwMDAiIHdpZHRoPSIxMDAwIiBoZWlnaHQ9IjEwMDAiIGZpbGw9IndoaXRlIj4KICAgIDxjaXJjbGUgY3g9IjUwMCIgY3k9IjUwMCIgcj0iNDUyLjMiIGZpbGw9Im5vbmUiIHN0cm9rZT0id2hpdGUiIHN0cm9rZS13aWR0aD0iNDguNyIgLz4KICAgIDxwYXRoIGQ9Ik0yMzkuMSA0MTUuNkwyMTQuNTMgNTIzLjZMMjYzLjg1IDUyMy42TDIzOS4xIDQxNS42Wk0yMDcuMjkgMzY3Ljg4TDI3MS4xIDM2Ny44OEwzNDIuMzMgNjMxLjc4TDI5MC4xOSA2MzEuNzhMMjczLjkyIDU2Ni41NkwyMDQuMTEgNTY2LjU2TDE4OC4yIDYzMS43OEwxMzYuMDUgNjMxLjc4TDIwNy4yOSAzNjcuODhaTTM3Ny4wMSA0MTMuODRMMzc3LjAxIDM2Ny44OEw1MzQuMTQgMzY3Ljg4TDUzNC4xNCA0MTMuODRMNDgxLjY1IDQxMy44NEw0ODEuNjUgNTg1LjgzTDUzNC4xNCA1ODUuODNMNTM0LjE0IDYzMS43OEwzNzcuMDEgNjMxLjc4TDM3Ny4wMSA1ODUuODNMNDI5LjUgNTg1LjgzTDQyOS41IDQxMy44NEwzNzcuMDEgNDEzLjg0Wk01NjguODggNDA2LjA1TDYyNy43NCA0MDYuMDVMNjI3Ljc0IDQ3MC41N0w1NjguODggNDcwLjU3TDU2OC44OCA0MDYuMDVaTTU2OC44OCA1MjkuMDhMNjI3Ljc0IDUyOS4wOEw2MjcuNzQgNTkzLjk1TDU2OC44OCA1OTMuOTVMNTY4Ljg4IDUyOS4wOFpNODUzLjkgNjMxLjc4TDc5OS45OSA2MzEuNzhMNzQ5LjYyIDU0NC40Nkw2OTkuNDIgNjMxLjc4TDY0NS41MSA2MzEuNzhMNzIyLjkzIDQ5Ny44TDY0Ny42MyAzNjcuODhMNzAxLjU0IDM2Ny44OEw3NDkuNjIgNDUxLjg0TDc5Ny44NyAzNjcuODhMODUxLjc4IDM2Ny44OEw3NzYuODQgNDk3LjhMODUzLjkgNjMxLjc4WiIgLz4KPC9zdmc%2BCg%3D%3D&labelColor=13171f)](https://0rwx.com)

A cheerful, sarcastic desk robot. The body is an M5Stack StackChan running the firmware in
[`firmware/`](firmware). The mind is a Rust service in [`brain/`](brain). They talk over Wi-Fi.

[SPEC.md](SPEC.md) describes how Blip behaves and why it is built this way.

## 1. Tools

[mise](https://mise.jdx.dev) installs Rust and PlatformIO, in the versions from [`mise.toml`](mise.toml):

```bash
mise trust && mise install
```

`mise tasks` lists everything you can run. The local voices also need Docker.

## 2. A voice

**Kokoro**, voice `af_bella`:

```bash
mise run kokoro
```

**[Voxi](https://huggingface.co/IOTEverythin/voxi-tts)**, a British voice that can sound sarcastic,
excited, sad and so on. The first time, this downloads the model (330 MB) and
[converts it](voices/convert_voxi.py):

```bash
mise run voxi
```

**ElevenLabs** needs no server, only an API key and a voice id.

Choose between them with one word: `provider` under `[voice]` in `brain/brain.toml`.

## 3. The brain

```bash
cp brain/brain.example.toml brain/brain.toml && cp .env.example .env
```

Fill in `.env`: at least `BLIP_TOKEN` and `MISTRAL_API_KEY`. Then:

```bash
mise run brain
```

Without a Mistral key, remove `[chat]` and `[transcriber]` from `brain.toml`. Blip then uses its
written lines and cannot hold a conversation.

### On a server

The brain is also a Docker image for amd64 and arm64: `niekkeijzer/blip-brain` on Docker Hub, and
`ghcr.io/niekkeijzer/blip-brain`. GitHub Actions publishes it after the checks pass: `edge` for every push
to `main`, and `1.2.3`, `1.2` and `latest` for a tag `v1.2.3`.

```yaml
services:
  blip:
    image: ghcr.io/niekkeijzer/blip-brain:edge
    restart: unless-stopped
    ports: ["8787:8787"]
    env_file: .env
    environment:
      TZ: Europe/Amsterdam
    volumes:
      - ./brain.toml:/config/brain.toml:ro
      - memory:/data

volumes:
  memory:
```

- The brain runs as user 65532, which must be able to read `brain.toml`: `chmod 644 brain.toml`.
- In a container, `localhost` is the container itself. Give the voice under `[voice]` another address.
- Afterwards, put the server's address in `firmware/data/config.json` and run `mise run config`.

## 4. The robot

This replaces the stock M5Stack firmware. To go back, use
[M5Burner](https://docs.m5stack.com/en/StackChan): search for StackChan, tick "Only Official", burn.

```bash
cp firmware/data/config.example.json firmware/data/config.json
```

Fill in your Wi-Fi (2.4 GHz only), the address of the machine that runs the brain, and the same token
as in `.env`. Use an IP address or a normal DNS name; names ending in `.local` do not work. Connect the
USB-C port **on the base**, then:

```bash
mise run flash
```

If the robot is not found, hold the reset button next to the microSD slot for 3 seconds until the LED
turns green, and try again.

| On the screen | Meaning |
|---|---|
| `no config` | `config.json` is missing or incomplete; run `mise run config` |
| `no wi-fi` | Wrong name or password, or a 5 GHz network |
| `no brain` | The brain is not running, the address or token is wrong, or the robot is on a separate (IoT) network that may not reach port 8787 on the brain |

If speech stutters, look at `signal` in the brain's `robot connected` line. Below -70 dBm the robot is too far
from the access point.

Talk to Blip by holding the screen. Touching its head only annoys it.

## 5. Things for Blip to react to

Anything can send an event. The known kinds are in
[`brain/personality/events.toml`](brain/personality/events.toml); others work too.

```bash
curl -X POST http://localhost:8787/events -H "Authorization: Bearer $BLIP_TOKEN" -H 'Content-Type: application/json' -d '{"kind": "build.failed", "title": "blip main", "detail": "3 tests failed"}'
```

- **Home Assistant**: fill in `[home_assistant]` in `brain.toml` and create a long-lived access token.
  For anything that needs logic, such as "the light has been on for 4 hours", let an automation call
  `/events` through a `rest_command`. `POST /listen` opens Blip's microphone.
- **Its own battery and signal in Home Assistant**: create an MQTT user, fill in `[mqtt]` in `brain.toml`
  and put the password in `.env` as `MQTT_PASSWORD`. A device called "Blip" then appears by itself.
- **GitHub Actions**: add a repository webhook for "Workflow runs" that points to
  `/webhooks/github`, with content type `application/json` and the secret from `.env`. GitHub has to be
  able to reach that address; otherwise let a step in the workflow call `/events`.
- **Coding agents**: let a hook call `/events` with `agent.started`, `agent.finished` or
  `agent.failed`. In Claude Code those are the `SessionStart` and `Stop` hooks.

## 6. Changing things

```bash
mise run check
```

GitHub Actions runs the same checks on every pull request and every push to `main`. `mise run docker`
builds the brain's image locally.

| To change | Edit |
|---|---|
| What Blip says, and how important an event is | `brain/personality/` |
| What an emotion looks and sounds like | `brain/src/emotion.rs` |
| Add an AI, voice or transcription service | `brain/src/services/` |
| Messages between brain and robot | Both `protocol` files and `protocol/fixtures/` |
| Shapes, light patterns | `firmware/src/face.cpp`, `firmware/src/lights.cpp` |
