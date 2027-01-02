# Third-party logos in Roost

Roost can show an assistant's own mark in the round token from `src/components/RoostToken.tsx`. The files ship with the app. Nothing is loaded from the network. A mark is used only when the owner's rules clearly allow that, and only as the owner published it.

The logos belong to their owners. Showing one here identifies that assistant's work. It does not mean the owner endorses Outrein, and it is not a partnership.

Checked on 1 January 2027. Where permission for use inside another app was missing or unclear, the letters stayed.

## Decisions

| Assistant | Decision | Why |
| --- | --- | --- |
| Claude Code | Keep letters (`Cl`) | Anthropic's trademark guidelines allow use only as specifically permitted and only in materials approved beforehand. The press kit has Claude Code files, and no such permission. |
| Codex | Keep letters (`Cx`) | OpenAI's brand page asks for use within its terms or with separate permission, no recolouring, and no suggestion of a partnership. The official Codex files are a lockup with the wordmark, which would not stay readable at 22 px without cropping the clear space the guidelines say to keep. |
| Cursor | Keep letters (`Cu`) | [cursor.com/brand](https://cursor.com/brand) offers logo files and asks to be called Cursor. The page and the download state no rules for use inside another app. |
| Copilot | Keep letters (`Cp`) | GitHub's brand toolkit says Copilot no longer has a standalone logo that heroes the Copilot icon, and asks for the product lockup. A lockup is not readable at 22 px. The toolkit also forbids changing a logo's dimensions, and says not to use GitHub marks without permission. The press kit still offers a Copilot icon; that does not override the current brand pages. |
| Grok Bot | Use the official mark | The brand guidelines allow the marks to be used, unaltered, to refer accurately to the service. The official pack includes a Grok Bot mark in black and white. |
| Any other tool | Keep letters | No logo is bundled for it. |

## Sources

### Claude Code

- Brand or press page: [anthropic.com/legal/trademark-guidelines](https://www.anthropic.com/legal/trademark-guidelines), effective 1 August 2024. Press kit from [anthropic.com/press-kit](https://www.anthropic.com/press-kit).
- Files inspected: Claude Code logo in Slate, Ivory and One-color, SVG and PNG, inside the press kit. No licence file was in the kit.
- Rules that apply: use only as specifically permitted and in materials approved beforehand; no alterations of colour, font or proportion; no implied sponsorship or endorsement; reasonable space around the mark.
- Decision: keep letters.

### Codex

- Brand page: [openai.com/brand](https://openai.com/brand/).
- Files inspected: `Codex-logos.zip` linked from that page, `OAI_Codex_Lockup_Black` and `OAI_Codex_Lockup_White`, SVG and PNG. No licence file was in the zip.
- Rules that apply: use the Codex logos in accordance with the usage terms or with separate permission; use the logo exactly as provided; do not recolour or modify it; do not imply endorsement or a partnership; keep the clear space built into the file; do not crop it.
- Decision: keep letters.

### Cursor

- Brand page: [cursor.com/brand](https://cursor.com/brand).
- Files inspected: `cursor-brand-assets.zip` from that page, including 2D cube marks, lockups, app icons and circular avatars, light and dark. The zip has no README, licence or terms file.
- Rules that apply: the page describes the files and the name Cursor. It does not say whether another app may show the logo. Marketplace publisher terms apply to marketplace plugins, not to this use.
- Decision: keep letters.

### Copilot

- Brand pages: [brand.github.com/brand-identity/copilot](https://brand.github.com/brand-identity/copilot), [brand.github.com/foundations/logo](https://brand.github.com/foundations/logo), [docs.github.com GitHub Logo Policy](https://docs.github.com/en/site-policy/other-site-policies/github-logo-policy). Press kit: [GitHub Universe 2026 press kit](https://sbs-comms.github.io/press-kit/).
- Files inspected: `GitHub_Copilot_Lockup`, `Copilot_Lockup` and `Copilot_Icon` from the press kit, black and white, with and without clear space. `GitHub_Logos.zip` from brand.github.com holds GitHub's own marks, not a Copilot product mark. No separate terms file was in the zips.
- Rules that apply: product lockups identify Copilot; the standalone Copilot icon is deprecated from 2025; do not modify the logos, including colour or dimensions; do not imply affiliation; permitted GitHub logo uses include showing an integration, less prominently than your own mark. The Copilot pages do not grant a compact mark that can sit unaltered in a 22 px circle.
- Decision: keep letters.

### Grok Bot

- Brand pages: [x.ai/legal/brand-guidelines](https://x.ai/legal/brand-guidelines) and [x.ai/brand](https://x.ai/brand).
- Files used: `GrokBot_Mark_Black.svg` and `GrokBot_Mark_White.svg` from the official logo pack linked on those pages. The same files sit in `src/assets/roost-logos/`. The zip has no README, licence or terms file.
- Rules that apply: use the marks only to refer accurately to the service; use the logos exactly as provided, without alteration or adjustment; black on light backgrounds and white on dark ones; do not recolour, outline, stretch or redraw them; keep other elements well clear; do not imply endorsement; do not use the marks in an app title, domain name, or as part of Outrein's own marks.
- Decision: use the official Grok Bot mark, black in light appearance and white in dark appearance. The token identifies Grok Bot's work and does not change the file. The assistant's name stays beside the token, or in the control's accessible name.

## What the app does

`RoostToken` draws Grok Bot's mark wherever that circle appears: the board buttons, cards, the task panel, the crew picker, Today and Connections. Every other tool keeps its letters. The token is decorative. The name remains as text next to it, or as the accessible name of the button or row.
