# Sprig Native roadmap

**Goal for v0.1:** A developer who has never used Sprig can install the CLI, create a small native Windows or Linux app from HTML and CSS, and ship it without bundling a browser engine. Aim for predictable support for a documented subset of HTML and CSS, not browser parity.

**Starting point:** The latest completed Codex report says the Windows and Linux forms demo works and the existing examples passed regression checks. The reported executable sizes exclude shared libraries; startup and memory were not remeasured. Codex has the five remaining items. Treat them as open until the checks pass.

## 1. Finish the desktop foundation

- [ ] Document which CSS properties style native widget interiors on each OS, and test text, background and control states wherever the backend supports them. Document any native OS constraints instead of claiming full CSS support.
- [ ] Make nested scrolling work: wheel over the inner pane moves it first, reaching the edge behaves consistently, and keyboard focus can bring a control into view.
- [ ] Make Tab and Shift+Tab follow one visible order across native and custom controls, skipping hidden and disabled controls.
- [ ] Test repeated form rows: edit two rows, then insert, reorder and delete rows without moving the values to the wrong item or losing focus unexpectedly.
- [ ] Validate Windows copy, cut and paste end to end with synthetic Unicode text; repeat Linux clipboard and form checks.

**Done when:** The same fixture passes on Windows and Linux, existing regression checks pass, and any unsupported cases are explicit. No push until the agreed checks pass.

## 2. Make the developer setup repeatable

- [ ] Verify the current CLI sequence on fresh Windows and Linux environments: install the pinned CLI, create a project from the forms template, run it, and build a release. Document the Rust version and system dependencies.
- [ ] Add Windows and Linux CI for compiler tests and starter builds. Keep interactive smoke-test steps explicit where CI cannot exercise the desktop session.
- [ ] Publish a quickstart, an HTML/CSS support matrix, and a troubleshooting page. Ask one other developer to follow the instructions without coaching.

**Done when:** That developer can launch and modify the starter from a clean checkout without a private SDK path or manual fixes.

## 3. Ship one useful demo and measure it

- [ ] Use **NEXUS Lite** as the showcase: two windows, a Notes editor with a saved draft, and a Motion Lab with one reversible dock animation. Keep reduced motion and keyboard-only use working. No terminal or native file explorer.
- [ ] Measure release executable and shipped package size, cold launch to usable UI, idle memory, and frame times on a repeatable drag. Record the device, OS, build settings, and what dependencies are included. Compare with the previous Sprig release first; compare with another framework only using the same workload and device.

**Done when:** Both platforms can run the demo, a user can complete the notes flow, and the measurement steps can be repeated.

## 4. Release a small developer preview

- [ ] Use a versioned v0.1 preview with a license, release notes, supported platforms, known limitations, and reproducible install instructions.
- [ ] Ask two or three developers to build a small tool and report blockers. Fix the recurring ones before expanding the feature list.

**Expand only when the preview holds up:** Prioritize form validation and accessibility based on real feedback. Defer macOS and mobile until there is a concrete app and someone who can verify that platform; defer general CSS parity and a large widget catalogue.

**Work rhythm:** Keep one milestone active. Each change gets one observable acceptance check. Start now by checking the five-item test report in the existing Project A Codex chat before treating the foundation as done.
