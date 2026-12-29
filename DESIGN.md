# Outtake design language

Outtake is a quiet cutting room. Its picture and timeline are the subjects. The interface must not compete with them or look like a separate product bolted on.

## Sources of truth

- `app/src/ui/theme.rs`: palette, fonts, sizes, shadows and corner radii. Use these tokens; do not invent a color system or use generic framework defaults. Outtake has one dark theme, intentionally; paper white is selection/primary action, orange is the playhead, red is recording/destructive events, and tape colors identify timeline material. Green and amber are brief feedback, not decorative accents.
- `app/src/ui/widgets.rs`: `tool`, `button`, `item`, `pick`, `toggle`, `popup`, `title`, `note`, `rule`, `card`. Prefer these over stock egui controls. For a new recurring control, extract a shared helper from an existing control.
- `app/src/edit/dialogs.rs`: Settings uses a modest 440-point panel, 22-point padding, 8-point item spacing, a 20-point bold heading, 13-point section titles, 12-point notes, 30-point choice fields, 32-point buttons and a simple footer. Keep settings pages in this family. Use the same field and popup as Sound device selection.
- `app/src/edit/bar.rs`: top-bar controls are small 32-point icon tools with hover labels, except major editing actions like Export/Record. New settings shortcuts are icon tools or menu items; do not make banners or competing call-to-action buttons.

## Interaction and language

- Prefer ordinary controls and short, descriptive labels. Do not use numbered setup wizards, repeated badges, marketing introductions, decorative AI/sparkle imagery or nested dashboard cards for straightforward settings.
- Group by what the setting controls, not steps in a sales funnel. Hide technical details and infrequent actions behind an ordinary native disclosure row. Do not hide warnings, permission scope, changes the user must consent to, errors or recovery actions.
- Reuse the existing icon family. Use a real connection/link metaphor for MCP, not a magic wand.
- One action per button. Use paper-white emphasis only when it is the primary action in that context; keep other actions neutral. Use normal tooltips for long paths and short descriptions. Actual paths, commands and configuration snippets use the existing monospaced font with wrapping/scrolling rather than overflowing a panel.
- For MCP, let the user choose a client and scoped folder explicitly. Reading client config, testing the broker and saving config are separate user-triggered actions. Show the exact file and planned change before consent; preserve unrelated settings and backups. Technical copy/manual configuration is optional disclosure. No background broker, polling or eager media initialization from a settings screen.
- English and Vietnamese are first-class. Use `tr` with paired entries in `vi.txt`. Measure translated labels, reserve space for icons/toggles, and allow wrapping or ellipsis with a full tooltip. Never rely on English length.

## Visual and performance gates

Compare the new screen against the actual native Settings screen, not a mockup. Run the authentic desktop app and inspect both English and Vietnamese, normal and 1000×640 minimum window, normal and enlarged interface modes. This app intentionally has no light theme. Check all meaningful setup states (empty, selected client/folder, popup, test, manual disclosure, review consent, saved/error), ensure controls are reachable, text does not overlap/clamp unintentionally, scrolling is predictable, and the footer stays reachable. Keep startup and idle unchanged; disk parsing and server tests are explicitly triggered and off the GUI thread. Run workspace tests and actual packaged MCP smoke on release.

### Floating controls and modal stability
Dropdowns and popovers are anchored overlays, never additional in-flow rows. Opening, closing, cancelling or navigating them must not change the geometry of the parent panel, trigger, footer or unrelated controls. Flip above/below and cap scrolling to the available viewport; keep rows equal width, and let Escape/outside click dismiss only the topmost control. Settings-page transitions must preserve the existing modal shell and veil without a blank or flickering frame. Verify actual built-app geometry before/open/after and capture transition frames at normal and minimum window sizes, in English/Vietnamese and every supported theme.

Connection setup keeps the same header, content viewport and footer through review, progress and success. The primary action stays in its fixed slot. A configuration review must identify the exact target file and directory scope, and the write requires explicit consent; a local handshake is not a claim that the AI host has connected.
