# Global Software Regulatory & Compliance Statement — Mithrandir

**Effective Date:** 2026-12-25  
**License:** `GPL-3.0-or-later` (see `LICENSE` and `NOTICE`)  
**Disclaimer:** This document summarizes good-faith technical and open-source compliance measures. It is **not** formal legal advice and does not substitute for qualified legal counsel in your jurisdiction.

## 1. Software Classification & Risk Scope
- Mithrandir is a **free, open-source, non-commercial desktop utility** for GNU/Linux system maintenance, diagnostics, power/scheduler tuning, and opt-in user-configured AI assistance.
- It is **not** a medical device, safety-critical system, financial instrument, or regulated enterprise SaaS service.
- Provided **"AS IS"**, without warranty of merchantability, fitness for a particular purpose, or non-infringement, to the maximum extent permitted by applicable law (including statutory consumer rights that cannot be waived).

## 2. Jurisdiction Alignment Matrix

| Jurisdiction | Key Frameworks | How Mithrandir Aligns |
|---|---|---|
| **EU / EEA** | GDPR, Cyber Resilience Act (CRA), AI Act, GPL-3.0 | Zero telemetry; local-only processing; transparent `SECURITY.md` vulnerability reporting; open source under `GPL-3.0-or-later`; opt-in AI features are strictly user-configured (no bundled foundation model, no hidden profiling/emotion recognition/biometrics). |
| **United States (US)** | CCPA/CPRA, FTC Act, Export/EAR, Open-Source Liability | Zero sale/sharing of personal info; truthful capability descriptions; standard open-source warranty/liability disclaimers; uses standard OS TLS/crypto libraries. |
| **Canada (CA)** | PIPEDA, Quebec Law 25 | Local-only data handling; no remote tracking, cookies, or automated decision-making affecting legal rights. |
| **Brazil (BR)** | LGPD, Marco Civil da Internet | No remote collection or storage of personal data by maintainer; open-source transparency and security contact. |
| **Montenegro / MENA (ME)** | ZZPL (Montenegro), UAE PDPL & regional equivalents | GDPR-aligned local-only architecture; zero cross-border transfers by the maintainer. |
| **Japan (JP)** | APPI | No collection, use, or third-party transfer of personal information by the maintainer. |
| **Australia (AU)** | Privacy Act 1988 (APPs), Australian Consumer Law (ACL) | No remote personal information collection; disclaimers explicitly preserve non-excludable statutory consumer guarantees where applicable. |
| **New Zealand (NZ)** | Privacy Act 2020, Consumer Guarantees Act | Zero personal data collection; disclaimers respect non-excludable statutory rights. |
| **Mexico (MX)** | LFPDPPP | Zero remote personal data collection, processing, or transfer by the maintainer. |

## 3. Open-Source & AI Transparency
- Full source code and dependency lockfile (`Cargo.lock`) are publicly available.
- **No bundled LLM/AI model** and **no silent command execution**: AI assistance is strictly opt-in, user-supplied, and requires explicit user confirmation before executing system commands.
- **Non-affiliation & trademarks:** See `NOTICE`.
- **Vulnerability disclosure:** See `SECURITY.md`.
- **Privacy details:** See `PRIVACY.md`.

## 4. Limitations & Non-Waivable Rights
Open-source software license disclaimers (`GPL-3.0-or-later` §§ 15–16) apply to the maximum extent permitted by law. Nothing in this repository limits rights or liabilities that cannot legally be excluded under mandatory local law (e.g., gross negligence, willful misconduct, or non-excludable statutory consumer guarantees).
