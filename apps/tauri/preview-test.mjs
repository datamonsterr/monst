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
const axeScript = process.env.AXE_SCRIPT;

async function checkAccessibility(page, surface) {
  if (!axeScript) return;
  const violations = await page.evaluate(async () => {
    const tags = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"];
    const result = await axe.run(document, { runOnly: { type: "tag", values: tags } });
    return result.violations
      .filter(({ impact }) => impact === "serious" || impact === "critical")
      .map(({ id, impact, nodes }) => ({ id, impact, targets: nodes.map(node => node.target) }));
  });
  assert.deepEqual(violations, [], `${surface} has serious or critical WCAG violations`);
}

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
    if (axeScript) await context.addInitScript({ path: axeScript });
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
    const handsetNav = page.getByRole("navigation", { name: "Handset destinations" });
    const menu = handsetNav.getByRole("button", { name: "Menu", exact: true });
    const drawer = page.getByRole("dialog", { name: "Sessions", exact: true });
    const closeMenu = drawer.getByRole("button", { name: "Close menu" });

    await main.getByRole("heading", { name: "Live work", exact: true }).waitFor();
    await main.getByRole("button", { name: /Confirm checkout recovery/ }).waitFor();
    assert.equal(await page.getByRole("navigation", { name: /breadcrumb/i }).count(), 0);
    assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).colorScheme), "dark");

    const toolbar = await page.locator(".app-topbar").boundingBox();
    if (width < 600) {
      assert.equal(await handsetNav.count(), 1, "Paired handset presents a bottom bar");
      const bar = await handsetNav.boundingBox();
      assert(bar.height >= 44 && bar.height <= 76 && bar.y + bar.height >= 849,
        "Handset navigation is compact and docked at the viewport bottom");
      assert.deepEqual(await handsetNav.getByRole("button").allTextContents(), ["Live work", "Needs review", "Devices", "Menu"]);
      for (const label of ["Live work", "Needs review", "Devices", "Menu"]) {
        const target = await handsetNav.getByRole("button", { name: label, exact: true }).boundingBox();
        assert(target.height >= 44 && target.width >= 44, `${label} meets the 44×44 handset target`);
      }
      assert.equal(await handsetNav.getByRole("button", { name: "Live work" }).getAttribute("aria-current"), "page");
      assert.equal(toolbar, null, "Paired handset omits the desktop top bar");
      assert.equal(await page.getByRole("button", { name: "Refresh" }).count(), 0, "Refresh stays inside Menu on handset");
    } else {
      assert.equal(await handsetNav.count(), 0);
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
    await checkAccessibility(page, `${width}px Live work`);
    await save("work");

    if (width < 600) {
      await menu.focus();
      await page.keyboard.press("Enter");
      await drawer.waitFor();
      const sheetBox = await drawer.boundingBox();
      assert(sheetBox.height >= 850 * .85 && sheetBox.height <= 850, "Handset drawer uses nearly the full viewport height");
      assert.equal(await drawer.getAttribute("aria-modal"), "true");
      assert.equal(await page.locator('nav[aria-label="Handset destinations"] button[aria-expanded]').getAttribute("aria-expanded"), "true");
      assert.equal(await main.evaluate(el => el.inert), true, "Background main is inert while drawer is open");
      assert.equal(await page.locator('nav[aria-label="Handset destinations"]').evaluate(el => el.inert), true,
        "Bottom bar is inert while drawer is open");
      await page.waitForFunction(el => el === document.activeElement, await closeMenu.elementHandle());
      const hasDrawerFocus = () => drawer.evaluate(el => el.contains(document.activeElement));
      await page.keyboard.press("Shift+Tab");
      assert.equal(await hasDrawerFocus(), true);
      assert.equal(await closeMenu.evaluate(el => el === document.activeElement), false);
      await page.keyboard.press("Tab");
      assert.equal(await closeMenu.evaluate(el => el === document.activeElement), true);
      for (let i = 0; i < 10; i++) {
        await page.keyboard.press("Tab");
        assert.equal(await hasDrawerFocus(), true, "Tab stays trapped inside the open handset drawer");
      }
      const release = drawer.getByRole("button", { name: "Release readiness", exact: true });
      const infrastructure = drawer.getByRole("button", { name: "Infrastructure follow-up", exact: true });
      const drawerSession = drawer.getByRole("button", { name: /Confirm checkout recovery/ });
      const capacity = drawer.getByRole("button", { name: /Check build capacity/ });
      assert.equal(await release.getAttribute("aria-expanded"), "true");
      assert.equal(await infrastructure.getAttribute("aria-expanded"), "false");
      await drawerSession.waitFor();
      await closeMenu.focus();
      await checkAccessibility(page, "Handset Menu drawer");
      await save("handset-sheet");
      await infrastructure.click();
      await capacity.waitFor();
      assert.equal(await infrastructure.getAttribute("aria-expanded"), "true");
      assert.equal(await release.getAttribute("aria-expanded"), "false");
      await release.click();
      await drawerSession.waitFor();
      await page.setViewportSize({ width, height: 300 });
      const drawerScroll = await drawer.evaluate(el => {
        const scrollable = [el, ...el.querySelectorAll("*")].find(node =>
          /auto|scroll/.test(getComputedStyle(node).overflowY) && node.scrollHeight > node.clientHeight);
        if (!scrollable) return 0;
        scrollable.scrollTop = scrollable.scrollHeight;
        return scrollable.scrollTop;
      });
      assert(drawerScroll > 0, "Drawer scrolls independently on a short handset");
      await page.evaluate(() => document.activeElement.blur());
      await page.keyboard.press("Escape");
      await drawer.waitFor({ state: "hidden" });
      await page.setViewportSize({ width, height: 850 });
      await page.waitForFunction(el => el === document.activeElement, await menu.elementHandle());
      assert.equal(await main.evaluate(el => el.inert), false, "Main is interactive again after closing drawer");
      await menu.click();
      await drawerSession.click();
      await main.getByRole("heading", { name: "Confirm checkout recovery", exact: true }).waitFor();
      await drawer.waitFor({ state: "hidden" });
      await main.getByRole("button", { name: /Back to list/ }).click();
      await main.getByRole("heading", { name: "Live work", exact: true }).waitFor();
      await page.waitForFunction(el => el === document.activeElement, await menu.elementHandle());
      await menu.click();
      await drawer.waitFor();
      await page.setViewportSize({ width: 1024, height: 850 });
      await drawer.waitFor({ state: "hidden" });
      await page.waitForFunction(() => !document.getElementById("main-content").inert);
      await sidebar.waitFor();
      await page.setViewportSize({ width, height: 850 });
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
    if (width >= 600) await page.locator(".app-topbar .connection").getByText("Disconnected", { exact: true }).waitFor();
    await main.getByRole("button", { name: /Confirm checkout recovery/ }).waitFor();
    await main.getByText(/Last confirmed/).waitFor();
    assert.equal(await main.getByRole("button", { name: "Start session" }).isDisabled(), true);
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), true);
    await save("offline");

    if (width < 600) {
      await menu.click();
      await drawer.getByText("Disconnected", { exact: true }).waitFor();
      await drawer.getByRole("button", { name: "Reconnect" }).click();
      await closeMenu.click();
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

    const destinations = width < 600 ? handsetNav : sidebar;
    const review = destinations.getByRole("button", { name: "Needs review", exact: true });
    await review.click();
    assert.equal(await review.getAttribute("aria-current"), "page");
    await main.getByRole("button", { name: /Review restart behavior/ }).click();
    const reviewHeading = main.getByRole("heading", { name: "Review restart behavior", exact: true });
    await page.waitForFunction(el => el === document.activeElement, await reviewHeading.elementHandle());
    const reviewTray = main.getByRole("region", { name: "Authorized operations" });
    assert.equal(await reviewTray.getByRole("button", { name: "Request changes" }).isDisabled(), true);
    await reviewTray.getByLabel("Reason for changes").fill("Clarify retry backoff interval");
    assert.equal(await reviewTray.getByRole("button", { name: "Request changes" }).isEnabled(), true);
    await save("review-composer");
    await main.getByRole("button", { name: /Back to list/ }).click();

    const devices = destinations.getByRole("button", { name: "Devices", exact: true });
    await devices.click();
    assert.equal(await devices.getAttribute("aria-current"), "page");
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

    const work = destinations.getByRole("button", { name: "Live work", exact: true });
    await work.click();
    await main.getByRole("heading", { name: "Live work", exact: true }).waitFor();
    assert.equal(await work.getAttribute("aria-current"), "page");

    const revokedUrl = new URL(base);
    revokedUrl.searchParams.set("fixture", "revoked");
    await page.goto(revokedUrl.href);
    await page.getByRole("button", { name: "Open sample project" }).click();
    await main.getByRole("button", { name: /Confirm checkout recovery/ }).waitFor();
    if (width < 600) {
      await menu.click();
      await drawer.getByRole("button", { name: "Refresh" }).click();
    } else {
      await page.locator(".app-topbar").getByRole("button", { name: "Refresh" }).click();
    }
    await main.getByText("The sample daemon revoked this device.", { exact: true }).waitFor();
    await main.getByRole("heading", { name: "Pair a device", exact: true }).waitFor();
    assert.equal(await handsetNav.count(), 0);
    assert.equal(await page.getByText(/Last confirmed|Confirm checkout recovery|Review restart behavior/).count(), 0);
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), true);
    await save("revoked");

    assert.deepEqual(pageErrors, []);
    await context.close();
    console.log(`${width}px native preview passed pairing, navigation, detail, reviews, offline reconciliation and revocation${axeScript ? ", with axe on representative screens" : ""}`);
  }
} finally {
  await browser.close();
  await rm(scratch, { recursive: true, force: true });
}
