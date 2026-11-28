import assert from "node:assert/strict";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || "playwright");
const base = new URL(process.env.MONST_PREVIEW_URL || "http://127.0.0.1:4178");
assert(["127.0.0.1", "localhost"].includes(base.hostname), "Use the local synthetic preview");
base.searchParams.set("fixture", "interrupt");
const capture = process.env.MONST_PREVIEW_CAPTURE;
if (capture) await mkdir(capture, { recursive: true });

const scratch = await mkdtemp(join(tmpdir(), "monst-preview-"));
const browser = await chromium.launch({
  executablePath: process.env.CHROMIUM_PATH || undefined,
});
try {
  for (const width of [390, 1280]) {
    const context = await browser.newContext({
      viewport: { width, height: 850 },
      hasTouch: width < 600,
      reducedMotion: "reduce",
      timezoneId: "UTC",
      locale: "en-US",
    });
    const page = await context.newPage();
    const save = async label => {
      if (!capture) return;
      await page.mouse.move(0, 0);
      await page.screenshot({ path: join(capture, `${label}-${width}.png`), animations: "disabled", caret: "hide" });
    };
    const pageErrors = [];
    page.on("pageerror", error => pageErrors.push(error.message));

    await page.goto(base.href);
    await page.getByRole("heading", { name: "Pair a device", exact: true }).waitFor();
    assert.equal(await page.evaluate(() => !!globalThis.__TAURI__), false);
    await page.getByRole("button", { name: "Try an expired code" }).click();
    await page.getByText("Invitation expired", { exact: true }).waitFor();
    await save("expired");

    if (width < 600) {
      await page.getByRole("button", { name: "Open sample project" }).click();
    } else {
      await page.getByLabel("Device name").fill("Sample desktop");
      await page.getByLabel("Invitation code").fill("monst-preview-sample");
      await page.getByRole("button", { name: "Check invitation" }).click();
      await page.getByRole("button", { name: "Confirm and pair" }).click();
    }

    const main = page.locator("#main-content");
    const sidebar = page.locator("#workspace-sidebar");

    await main.getByRole("heading", { name: "Live work", exact: true }).waitFor();
    await main.getByRole("button", { name: /Confirm checkout recovery/ }).waitFor();
    assert.equal(await page.getByRole("navigation", { name: /breadcrumb/i }).count(), 0);
    assert.equal(await page.getByRole("navigation", { name: "Handset destinations" }).count(), 0);
    assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).colorScheme), "dark");

    const toolbar = await page.locator(".app-topbar").boundingBox();
    if (width < 600) {
      const sheetToggle = page.getByRole("button", { name: "Open navigation" });
      await sheetToggle.waitFor();
      const toggleBox = await sheetToggle.boundingBox();
      assert(toggleBox.height >= 44 && toggleBox.width >= 44, "Handset sheet toggle meets 44x44 touch target");
      assert.equal(await page.locator(".project-select select:visible").count(), 0, "Handset keeps project select inside the sheet");
    } else {
      assert(toolbar.height >= 44 && toolbar.height <= 48, "Desktop topbar stays compact");
      assert.equal(await page.locator(".project-select select:visible").count(), 1, "Desktop has a single project picker");
      await sidebar.waitFor();
      const expandedBox = await sidebar.boundingBox();
      assert(expandedBox.x === 0 && expandedBox.width >= 200, "Desktop sidebar docks on the left");
      await sidebar.getByRole("button", { name: /Confirm checkout recovery/ }).waitFor();

      await page.getByRole("button", { name: "Collapse sidebar" }).click();
      const collapsedBox = await sidebar.boundingBox();
      assert(collapsedBox.width <= 72, "Desktop sidebar collapses to an icon rail");
      await sidebar.getByRole("button", { name: "Live work", exact: true }).waitFor();
      await sidebar.getByRole("button", { name: "Needs review", exact: true }).waitFor();
      await sidebar.getByRole("button", { name: "Devices", exact: true }).waitFor();
      await save("sidebar-collapsed");
      await page.getByRole("button", { name: "Expand sidebar", exact: true }).click();
      assert((await sidebar.boundingBox()).width >= 200);
    }

    assert.equal(await main.getByRole("button", { name: "List", exact: true }).getAttribute("aria-pressed"), "true");
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), true);
    await save("work");

    if (width < 600) {
      await page.getByRole("button", { name: "Open navigation" }).click();
      await sidebar.waitFor();
      const sheetBox = await sidebar.boundingBox();
      assert(sheetBox.x === 0 && sheetBox.y === 0 && sheetBox.width > 180, "Handset sheet opens from the left");
      assert.equal(await main.evaluate(el => el.inert), true, "Background main is inert while drawer is open");
      assert.equal(await page.locator(".app-topbar").evaluate(el => el.inert), true, "Topbar is inert while drawer is open");
      await page.waitForFunction(() => document.activeElement?.id === "sidebar-sheet-close");
      await page.keyboard.press("Shift+Tab");
      assert.equal(await page.evaluate(() => document.getElementById("workspace-sidebar")?.contains(document.activeElement)), true);
      assert.notEqual(await page.evaluate(() => document.activeElement?.id), "sidebar-sheet-close");
      await page.keyboard.press("Tab");
      await page.waitForFunction(() => document.activeElement?.id === "sidebar-sheet-close");
      for (let i = 0; i < 10; i++) {
        await page.keyboard.press("Tab");
        assert.equal(await page.evaluate(() => document.getElementById("workspace-sidebar")?.contains(document.activeElement)), true,
          "Tab stays trapped inside the open handset drawer");
      }
      await save("handset-sheet");
      await page.keyboard.press("Escape");
      await page.waitForFunction(() => document.activeElement?.id === "sidebar-sheet-toggle");
      assert.equal(await main.evaluate(el => el.inert), false, "Main is interactive again after closing drawer");
    }

    const filter = main.getByRole("searchbox", { name: "Filter work" });
    await filter.fill("checkout");
    await main.getByRole("button", { name: /Confirm checkout recovery/ }).click();
    await main.getByRole("heading", { name: "Confirm checkout recovery", exact: true }).waitFor();
    await main.getByRole("heading", { name: "Activity", exact: true }).waitFor();
    assert.equal(await main.getByText(/entries$/).count(), 0, "Activity header omits entry count");
    assert.equal(await main.getByText("Session event", { exact: true }).count(), 0, "Activity omits repeated Session event labels");
    const tray = main.getByRole("region", { name: "Authorized operations" });
    await tray.waitFor();
    assert.equal(await tray.locator("textarea").count(), 0, "Session detail does not render a fake prompt input");
    assert.equal(await tray.locator(".context-chip").count(), 0, "Operations tray omits duplicate scope chips");
    await tray.getByRole("button", { name: "Pause", exact: true }).waitFor();

    const inspector = page.getByRole("complementary", { name: "Item metadata" });
    await inspector.waitFor();
    const disclosure = inspector.locator("details.context-disclosure");
    const summary = disclosure.locator("summary");
    if (width >= 1200) {
      assert.equal(await disclosure.evaluate(el => el.open), true, "Right context is open by default on wide desktop");
      await summary.click();
      assert.equal(await disclosure.evaluate(el => el.open), false, "Right context collapses on desktop");
      await summary.click();
      assert.equal(await disclosure.evaluate(el => el.open), true, "Right context re-expands on desktop");
    } else {
      assert.equal(await disclosure.evaluate(el => el.open), false, "Context disclosure starts collapsed on handset");
      await summary.focus();
      await page.keyboard.press("Enter");
      assert.equal(await disclosure.evaluate(el => el.open), true, "Keyboard Enter opens Context disclosure on handset");
      await inspector.getByText("sample-daemon", { exact: true }).waitFor();
      await page.keyboard.press("Space");
      assert.equal(await disclosure.evaluate(el => el.open), false, "Keyboard Space collapses Context disclosure on handset");
    }
    await save("run-detail");

    await main.getByRole("button", { name: /Back to list/ }).click();
    assert.equal(await filter.inputValue(), "checkout");
    await page.waitForFunction(() => document.activeElement?.id === "item-run-checkout");
    await filter.fill("");

    await main.getByRole("button", { name: "Graph", exact: true }).click();
    await main.getByRole("group", { name: "Session graph" }).waitFor();
    await main.getByRole("button", { name: "List", exact: true }).click();

    await main.getByRole("button", { name: "Start session" }).click();
    const confirm = page.getByRole("dialog");
    await confirm.getByText("sample-daemon", { exact: true }).waitFor();
    await confirm.getByText("Release readiness", { exact: true }).waitFor();
    await confirm.getByRole("button", { name: "Confirm start" }).click();
    await main.getByText("Checking outcome", { exact: true }).waitFor();
    await page.locator(".app-topbar .connection").getByText("Disconnected", { exact: true }).waitFor();
    await main.getByRole("button", { name: /Confirm checkout recovery/ }).waitFor();
    await main.getByText(/Last confirmed/).waitFor();
    assert.equal(await main.getByRole("button", { name: "Start session" }).isDisabled(), true);
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), true);
    await save("offline");

    if (width < 600) {
      await page.getByRole("button", { name: "Open navigation" }).click();
      await sidebar.getByRole("button", { name: "Reconnect" }).click();
      await page.getByRole("button", { name: "Close navigation" }).click();
    } else {
      await page.locator(".app-topbar").getByRole("button", { name: "Reconnect" }).click();
    }
    await main.getByText("The sample runtime confirmed the action.", { exact: true }).waitFor();
    assert.equal(await main.getByText("Checking outcome", { exact: true }).count(), 0);

    const firstProject = main.getByRole("button", { name: "Release readiness", exact: true });
    const secondProject = main.getByRole("button", { name: "Infrastructure follow-up", exact: true });
    if (width < 600) {
      const expanded = await main.locator(".project-group.expanded").boundingBox();
      assert(expanded.height > 620, "Open project fills the handset workspace");
    }
    await firstProject.click();
    await main.getByRole("button", { name: /Confirm checkout recovery/ }).waitFor({ state: "hidden" });
    await secondProject.click();
    await main.getByRole("button", { name: /Check build capacity/ }).waitFor();
    assert.equal(await main.getByRole("button", { name: /Confirm checkout recovery/ }).count(), 0);
    await firstProject.click();
    await main.getByRole("button", { name: /Confirm checkout recovery/ }).waitFor();

    if (width < 600) await page.getByRole("button", { name: "Open navigation" }).click();
    await sidebar.getByRole("button", { name: "Needs review", exact: true }).click();
    await main.getByRole("button", { name: /Review restart behavior/ }).click();
    await main.getByRole("heading", { name: "Review restart behavior", exact: true }).waitFor();
    const reviewTray = main.getByRole("region", { name: "Authorized operations" });
    assert.equal(await reviewTray.getByRole("button", { name: "Request changes" }).isDisabled(), true);
    await reviewTray.getByLabel("Reason for changes").fill("Clarify retry backoff interval");
    assert.equal(await reviewTray.getByRole("button", { name: "Request changes" }).isEnabled(), true);
    await save("review-composer");
    await main.getByRole("button", { name: /Back to list/ }).click();

    if (width < 600) await page.getByRole("button", { name: "Open navigation" }).click();
    await sidebar.getByRole("button", { name: "Devices", exact: true }).click();
    await main.getByRole("button", { name: "Create pairing invitation" }).click();
    const qr = main.getByRole("img", { name: "Pairing invitation QR" });
    const qrFile = join(scratch, "expired.png");
    await qr.screenshot({ path: qrFile });
    const scanning = await context.newPage();
    scanning.on("pageerror", error => pageErrors.push(error.message));
    await scanning.goto(base.href);
    await scanning.getByLabel("Scan a QR image").setInputFiles(qrFile);
    await scanning.getByText("Invitation expired", { exact: true }).waitFor();
    await scanning.close();

    const revokedUrl = new URL(base);
    revokedUrl.searchParams.set("fixture", "revoked");
    await page.goto(revokedUrl.href);
    await page.getByRole("button", { name: "Open sample project" }).click();
    await main.getByRole("button", { name: /Confirm checkout recovery/ }).waitFor();
    if (width < 600) {
      await page.getByRole("button", { name: "Open navigation" }).click();
      await sidebar.getByRole("button", { name: "Refresh" }).click();
    } else {
      await page.locator(".app-topbar").getByRole("button", { name: "Refresh" }).click();
    }
    await main.getByText("The sample daemon revoked this device.", { exact: true }).waitFor();
    await main.getByRole("heading", { name: "Pair a device", exact: true }).waitFor();
    assert.equal(await page.getByText(/Last confirmed|Confirm checkout recovery|Review restart behavior/).count(), 0);
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), true);
    await save("revoked");

    assert.deepEqual(pageErrors, []);
    await context.close();
    console.log(`${width}px synthetic pairing, QR, collapsible sidebar, trapped left drawer, collapsible context disclosure, activity detail, composer, offline cache, revoked cache, and reconciliation passed`);
  }
} finally {
  await browser.close();
  await rm(scratch, { recursive: true, force: true });
}
