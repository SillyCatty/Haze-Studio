# Haze Graphite UI standard

Haze Capture borrows the visual language of our companion project, [Haze](https://github.com/imnotfisy/Haze), rather than copying another recorder's interface.

- Page #101114; raised panels #1b1c20; deep surface #222328; steel primary #f1f1f3; muted text #b4b5bd. Green is a functional success/status accent, not a decorative fill.
- Pill-shaped primary/secondary controls, compact circular window actions, consistent 24×24 stroke vector icons.
- Menus and select popovers use the same inset dark surface, 15px outer radius, 9px action radius, visible shadows and a single anchored popup layer.
- Effects are local to the moving element. Use transform/opacity for motion; steady click targets, no decorative loops, no permanent backdrop blur across large moving content. Respect reduced motion and provide Lightweight effects mode.
- Tool menus must provide keyboard navigation, focus restoration, Escape dismissal, viewport-safe positioning and clear disabled states.
- Keep primary actions visible; provide secondary edits via context menus. Never remove keyboard accessibility.
- Target actual signed-off functions before claiming a feature is supported. Preserve user recordings and make every capture explicit.

Frame transformations use normalized stage coordinates rather than device pixels; drag updates are applied at animation-frame cadence, and persistence happens after gestures. Independent edge/corner handles, keyboard arrows and proportional resizing must remain usable without layout thrash.
