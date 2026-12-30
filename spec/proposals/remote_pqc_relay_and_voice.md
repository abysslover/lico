# Lico Remote PQC Access and On-Device Voice Architecture (Draft)

- Status: `draft` (product security and architecture proposal; not scheduled or approved for implementation yet)
- Date: `2026-12-30`
- Scope boundary: Host-side local bridge contract, optional web/mobile client UI, and on-device speech-to-text input only. Lico remains a lightweight local host (`127.0.0.1` / Unix socket only) for unmodified provider CLIs (`claude`, `codex`, `agy`, and opt-in local servers); it does not replace provider harnesses, touch provider sign-in tokens, or expose raw internet ports.

---

## 1. Threat Model and Why Hard Security Invariants Come First

Lico is a high-privilege local control plane: sessions often run with `auto` file-edit and shell permissions on the user's workstation. Any remote access bug (HTTP parser flaw, auth bypass, prompt injection, or compromised web frontend) can escalate directly into workstation RCE.

Therefore, remote mobile voice access MUST obey **four non-negotiable security invariants**:

1. **`lico host` Stays Strictly Local (`127.0.0.1` / Unix Socket Only):**
   - Do **not** build a custom VPN, relay server, or internet-facing listener inside `lico host`.
   - Delegate network transport and Post-Quantum Cryptography (PQC) exclusively to vetted external infrastructure (TLS 1.3 `X25519MLKEM768` mTLS edge, WireGuard with Rosenpass PQC `PresharedKey` rotation, and/or OpenSSH with `restrict,command=...` forced-command bridges).
2. **Client Trust Boundary (No Untrusted Relay Serving PWA JS):**
   - True end-to-end PQC over an untrusted blind relay holds **only** when the client binary is locally installed, signed, and certificate-pinned (native mobile app).
   - If a mobile WebApp (PWA) is used, its HTML/JS/WASM assets MUST be served directly from a **user-trusted host** over PQC HTTPS (`X25519MLKEM768` + mTLS), never from an untrusted third-party or blind relay server (otherwise a compromised relay could serve modified JS and capture plaintext/keys in the browser).
3. **Hard Separation Between Passive Notes/Transcripts and Agent Execution (No `auto` Routing):**
   - Passive note/meeting transcription pipelines MUST have **zero permission** to invoke Lico agent execution (`session.send`).
   - Never rely on an LLM `auto` classifier to decide whether spoken audio triggers an `auto`-mode coding agent (prevents prompt injection and misrecognition execution).
4. **Phased Least-Privilege Control (Dashboard Approval First):**
   - **Stage 1 (Safest Remote Value):** Read-only status (`status`, `session list`, `board cards`) + **Decision Dashboard card approval/rejection (`decision answer`) only**. No free-form prompt injection is possible; the user only picks from options already proposed on the workstation.
   - **Stage 2 (Opt-In Interactive Send):** Allowlisted `session.send` ONLY after on-screen transcript preview and explicit user tap (`explicit_confirm: true`), routed through a minimal forced-command local bridge (`lico-voice-bridge`).

---

## 2. Clean 3-Layer Architecture

```text
[1. Client Device: Trusted-Host PWA (WASM) or Signed Native App (ARM64)]
  Microphone -> On-device STT (media/stt, pure-Rust Apache-2.0 tinyasr)
   - Zero raw audio leaves the device by default
   - Channel A (Notes/Transcripts): timestamped JSONL segments -> passive storage only (0 Lico authority)
   - Channel B (Lico Remote Control): explicit UI action -> Dashboard decision or previewed session send
       |
       |  Vetted PQC Transport Layer (external to `lico host`, zero custom crypto):
       |  - Option 1: TLS 1.3 Hybrid PQC (X25519MLKEM768, NIST FIPS 203) + mTLS (future Ed25519 + ML-DSA-65, FIPS 204)
       |  - Option 2: WireGuard + automated PQC KEM PSK rotation (Rosenpass pattern, native client)
       v
[2. User-Owned Edge / Gateway (outside `lico host`)]
  - Handles mTLS / PQC termination, rate limiting, audit log, and offline job queue
  - Reaches workstation via outbound-only SSH tunnel / forced-command key (`restrict,command="lico-voice-bridge"`)
       |
       |  Restricted allowlist IPC only (no arbitrary shell)
       v
[3. Workstation: `lico-voice-bridge` -> `lico host` (127.0.0.1 / Unix socket)]
  - `lico host` stays strictly loopback-only and lightweight (`+0 MiB` idle overhead)
  - Stage 1 allowlist: `status`, `session.list`, `board.cards`, `decision.answer`
  - Stage 2 allowlist: `session.send` (explicit preview confirmation + session allowlist)
```

---

## 3. On-Device Voice Engine (`media/stt` / Apache-2.0 `tinyasr`)

- Backed by a domain-neutral, pure-Rust STT component wrapping Apache-2.0 `tinyasr` (`0` external crates, runtime SIMD dispatch, strictly zero GPL dependencies).
- Single Rust core compiles cleanly across **four targets**:
  - `wasm32-unknown-unknown` (PWA hosted on a trusted server)
  - `aarch64-linux-android` (signed native Android app with screen-off `Foreground Service` recording and certificate pinning)
  - `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc` (optional on-demand desktop helper)
- **Zero Idle Footprint (`+0 MiB` on `lico gui` / `lico host`):** Quantized weights (`~31-36 MiB` per language pack + `~1.85 MiB` Silero VAD) are never bundled in Lico binaries or Git repositories. They download only on explicit user opt-in with strict SHA-256 verification and live on the client device (or an on-demand worker unloaded after idle timeout).
- **Resampling:** Built-in pure-safe anti-aliased resampler converts `48 kHz` / `44.1 kHz` microphone PCM to `16 kHz`.

---

## 4. Candidate Implementation Roadmap (100% Rust + TypeScript)

| Candidate Stage | Deliverable | Security Exit Proof |
|---|---|---|
| **Stage 1: Minimal Forced-Command Bridge** | Standalone pure-Rust `lico-voice-bridge` CLI exposing only read-only status + `board.cards` + `decision.answer` over stdin/stdout JSON | Zero arbitrary command execution under `authorized_keys` `restrict,command=...`; `lico host` opens 0 non-loopback ports; `+0 MiB` idle RSS |
| **Stage 2: Trusted-Host Mobile WebApp (Dashboard + Voice Preview)** | Mobile PWA served by a user-trusted PQC HTTPS (`X25519MLKEM768` + mTLS) host with `wasm32` `media/stt` | Verified TLS 1.3 `X25519MLKEM768` handshake; mTLS rejects unauthenticated devices; Dashboard card approval works end-to-end |
| **Stage 3: Previewed `session.send` + Optional Native Mobile App** | Opt-in allowlisted `session.send` (`explicit_confirm: true`) and signed native Android app (`aarch64-linux-android` `media/stt` + certificate pinning + optional WireGuard/Rosenpass) | Passive transcript channel proven incapable of invoking `session.send`; 1-hour screen-off recording syncs cleanly with zero dropped segments |
