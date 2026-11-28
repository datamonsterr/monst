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
    });
    const page = await context.newPage();
    const pageErrors = [];
    page.on("pageerror", error => pageErrors.push(error.message));
    await page.goto(base.href);
    await page.getByRole("heading", { name: "Pair a device", exact: true }).waitFor();
    assert.equal(await page.evaluate(() => !!globalThis.__TAURI__), false);
    await page.getByRole("button", { name: "Try an expired code" }).click();
    await page.getByText("Invitation expired", { exact: true }).waitFor();
    if (capture) await page.screenshot({ path: join(capture, `expired-${width}.png`) });
    if (width < 600) {
      await page.getByRole("button", { name: "Open sample project" }).click();
    } else {
      await page.getByLabel("Device name").fill("Sample desktop");
      await page.getByLabel("Invitation code").fill("monst-preview-sample");
      await page.getByRole("button", { name: "Check invitation" }).click();
      await page.getByRole("button", { name: "Confirm and pair" }).click();
    }
    await page.getByRole("heading", { name: "Live work", exact: true }).waitFor();
    await page.getByRole("button", { name: /Confirm checkout recovery/ }).waitFor();
    assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).colorScheme), "dark");
    if (width < 600) {
      const nav = page.getByRole("navigation", { name: "Handset destinations" });
      await nav.waitFor();
      assert((await nav.boundingBox()).y >= 790);
      assert((await nav.getByRole("button", { name: "Menu" }).boundingBox()).height >= 44);
    } else {
      const toolbar = await page.locator(".app-topbar").boundingBox();
      assert(toolbar.height >= 44 && toolbar.height <= 48);
    }
    assert.equal(await page.getByRole("button", { name: "List", exact: true }).getAttribute("aria-pressed"), "true");
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), true);
    if (capture) await page.screenshot({ path: join(capture, `work-${width}.png`) });

    const filter = page.getByRole("searchbox", { name: "Filter work" });
    await filter.fill("checkout");
    await page.getByRole("button", { name: /Confirm checkout recovery/ }).click();
    await page.getByRole("heading", { name: "Confirm checkout recovery", exact: true }).waitFor();
    await page.getByRole("button", { name: "Back to list" }).click();
    assert.equal(await filter.inputValue(), "checkout");
    await page.waitForFunction(() => document.activeElement?.id === "item-run-checkout");
    await filter.fill("");
    await page.getByRole("button", { name: "Graph", exact: true }).click();
    await page.getByRole("group", { name: "Session graph" }).waitFor();
    await page.getByRole("button", { name: "List", exact: true }).click();

    await page.getByRole("button", { name: "Start session" }).click();
    const confirm = page.getByRole("dialog");
    await confirm.getByText("sample-daemon", { exact: true }).waitFor();
    await confirm.getByText("Release readiness", { exact: true }).waitFor();
    await confirm.getByRole("button", { name: "Confirm start" }).click();
    await page.getByText("Checking outcome", { exact: true }).waitFor();
    await page.locator(width < 600 ? ".handset-offline" : ".app-topbar .connection")
      .getByText("Disconnected", { exact: true }).waitFor();
    if (width < 600) await page.getByRole("button", { name: "Menu", exact: true }).click();
    await page.getByRole("button", { name: "Reconnect" }).click();
    if (width < 600) await page.getByRole("button", { name: "Close menu" }).click();
    await page.getByText("The sample runtime confirmed the action.", { exact: true }).waitFor();
    assert.equal(await page.getByText("Checking outcome", { exact: true }).count(), 0);

    const firstProject = page.getByRole("button", { name: "Release readiness", exact: true });
    const secondProject = page.getByRole("button", { name: "Infrastructure follow-up", exact: true });
    if (width < 600) {
      const expanded = await page.locator(".project-group.expanded").boundingBox();
      assert(expanded.height > 680, "Open project fills the handset workspace");
    }
    await firstProject.click();
    await page.getByRole("button", { name: /Confirm checkout recovery/ }).waitFor({ state: "hidden" });
    await secondProject.click();
    await page.getByRole("button", { name: /Check build capacity/ }).waitFor();
    assert.equal(await page.getByRole("button", { name: /Confirm checkout recovery/ }).count(), 0);
    await firstProject.click();
    await page.getByRole("button", { name: /Confirm checkout recovery/ }).waitFor();
    await page.getByRole("button", { name: "Needs review", exact: true }).click();
    await page.getByRole("button", { name: /Review restart behavior/ }).click();
    await page.getByRole("heading", { name: "Review restart behavior" }).waitFor();
    await page.getByRole("button", { name: "Back to list" }).click();
    await page.getByRole("button", { name: "Devices", exact: true }).click();
    await page.getByRole("button", { name: "Create pairing invitation" }).click();
    const qr = page.getByRole("img", { name: "Pairing invitation QR" });
    const qrFile = join(scratch, "expired.png");
    await qr.screenshot({ path: qrFile });
    const scanning = await context.newPage();
    scanning.on("pageerror", error => pageErrors.push(error.message));
    await scanning.goto(base.href);
    await scanning.getByLabel("Scan a QR image").setInputFiles(qrFile);
    await scanning.getByText("Invitation expired", { exact: true }).waitFor();
    assert.deepEqual(pageErrors, []);
    await context.close();
    console.log(`${width}px synthetic pairing, QR, project controls, reconnect, and review passed`);
  }
} finally {
  await browser.close();
  await rm(scratch, { recursive: true, force: true });
}
