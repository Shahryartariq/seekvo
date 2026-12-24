import { expect, test, type Page } from "@playwright/test";

const SAMPLE_COUNT = "2,394";

function field(page: Page) {
  return page.getByLabel("Try it on a sample drive");
}

function status(page: Page) {
  return page.getByRole("status");
}

function results(page: Page) {
  return page.getByRole("list", { name: "Sample results" }).getByRole("listitem");
}

test.beforeEach(async ({ page }) => {
  await page.goto("/");
});

test("starts with a search for invoice already shown", async ({ page }) => {
  await expect(field(page)).toHaveValue("invoice");
  await expect(status(page)).toHaveText(`139 matches in ${SAMPLE_COUNT} sample files`);
  await expect(results(page)).toHaveCount(8);
  await expect(page.getByText("Showing the first 8.")).toBeVisible();
});

test("narrows the results as words are added, and marks every word", async ({ page }) => {
  await field(page).fill("invoice march 2026");
  await expect(status(page)).toContainText(`2 matches in ${SAMPLE_COUNT} sample files in`);
  await expect(results(page)).toHaveCount(2);
  for (const row of await results(page).all()) {
    const marked = (await row.locator("mark").allTextContents()).map((text) => text.toLowerCase());
    expect(marked).toEqual(expect.arrayContaining(["invoice", "march", "2026"]));
  }
  await expect(page.getByText("Showing the first")).toHaveCount(0);
});

test("filters by extension with ext:", async ({ page }) => {
  await field(page).fill("ext:MP4");
  await expect(status(page)).toContainText("60 matches");
  for (const name of await results(page).locator(".demo-name").allTextContents()) {
    expect(name).toMatch(/\.mp4$/);
  }
});

test("finds a path typed with either separator and highlights it", async ({ page }) => {
  for (const typed of ["notes\\todo", "notes/todo"]) {
    await field(page).fill(typed);
    await expect(status(page)).toContainText("1 match in");
    const row = results(page).first();
    await expect(row).toContainText("todo.md");
    await expect(row.locator("mark")).toHaveText(["Notes", "todo"]);
  }
});

test("says so when nothing matches, and shows no results", async ({ page }) => {
  await field(page).fill("zzqx");
  await expect(status(page)).toHaveText(
    "No sample file matches that. Try invoice, ext:mp4 or report 2026.",
  );
  await expect(results(page)).toHaveCount(0);
});

test("goes back to the ready message when the field is cleared", async ({ page }) => {
  await field(page).fill("");
  await expect(status(page)).toHaveText(`${SAMPLE_COUNT} sample files ready. Start typing.`);
  await expect(results(page)).toHaveCount(0);
  await field(page).fill("   ");
  await expect(status(page)).toHaveText(`${SAMPLE_COUNT} sample files ready. Start typing.`);
  await field(page).fill("ext:");
  await expect(status(page)).toHaveText(`${SAMPLE_COUNT} sample files ready. Start typing.`);
});

test("runs an example search when its button is pressed", async ({ page }) => {
  await page.getByRole("button", { name: "ext:mp4" }).click();
  await expect(field(page)).toHaveValue("ext:mp4");
  await expect(status(page)).toContainText("60 matches");

  await page.getByRole("button", { name: "node_modules react" }).click();
  await expect(field(page)).toHaveValue("node_modules react");
  await expect(results(page).first()).toContainText("node_modules");
});

test("example buttons work from the keyboard", async ({ page }) => {
  const button = page.getByRole("button", { name: "hunza" });
  await button.focus();
  await page.keyboard.press("Enter");
  await expect(field(page)).toHaveValue("hunza");
  await expect(status(page)).toContainText("matches");
});

test("copes with a very long query without breaking the layout", async ({ page }) => {
  await field(page).fill("a".repeat(2000));
  await expect(status(page)).toContainText("No sample file matches that.");
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
});

test("keeps working with the network off, since it runs in the browser", async ({
  page,
  context,
}) => {
  await expect(status(page)).toContainText("139 matches");
  await context.setOffline(true);
  await field(page).fill("hunza ext:jpg");
  await expect(status(page)).toContainText("matches");
  await expect(results(page).first()).toContainText(".jpg");
  await context.setOffline(false);
});

test("treats markup in the query as plain text", async ({ page }) => {
  await field(page).fill('<img src=x onerror="window.__hit=1">');
  await expect(status(page)).toContainText("No sample file matches that.");
  expect(await page.evaluate(() => (window as { __hit?: number }).__hit)).toBeUndefined();
});
