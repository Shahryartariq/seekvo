import { expect, test } from "@playwright/test";

const REPO_URL = "https://github.com/Shahryartariq/seekvo";

test("loads with every section and no console errors", async ({ page }) => {
  const errors: string[] = [];
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });
  page.on("pageerror", (error) => errors.push(error.message));

  const response = await page.goto("/");
  expect(response?.status()).toBe(200);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(
    "Find any file on your PC before you finish typing.",
  );
  for (const name of [
    "See where the space went.",
    "Clear out the copies.",
    "Tidy up, with your say-so.",
    "Nothing leaves your PC.",
    "Where the build stands.",
    "Follow the build.",
  ]) {
    await expect(page.getByRole("heading", { level: 2, name })).toBeVisible();
  }
  await expect(page.getByText("there is nothing to download yet")).toBeVisible();
  expect(errors).toEqual([]);
});

test("labels the sample data as samples", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByText("Sample results from a made-up drive.")).toBeVisible();
  await expect(page.getByText("Sample suggestions. Nothing moves until you approve it.")).toBeVisible();
  await expect(page.getByText(/A sample 512 GB drive/)).toBeVisible();
});

test("says where the build stands without promising a download", async ({ page }) => {
  await page.goto("/");
  const intro = page.locator(".stages-intro");
  await expect(intro).toContainText("search engine");
  await expect(intro).not.toContainText("design stage");
  await expect(page.getByText(/download now|install now/i)).toHaveCount(0);
});

test("draws the disk map to fit the screen, with the numbers for screen readers", async ({
  page,
  isMobile,
}) => {
  await page.goto("/");
  await expect(page.locator(".map-frame-wide")).toBeVisible({ visible: !isMobile });
  await expect(page.locator(".map-frame-tall")).toBeVisible({ visible: isMobile });
  await expect(page.locator(".map .visually-hidden li")).toHaveCount(16);
});

test("links to the repository from the header and the follow section", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("link", { name: "GitHub", exact: true })).toHaveAttribute(
    "href",
    REPO_URL,
  );
  await expect(page.getByRole("link", { name: "Watch Seekvo on GitHub" })).toHaveAttribute(
    "href",
    REPO_URL,
  );
});

test("never scrolls sideways on a narrow phone", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 700 });
  await page.goto("/");
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
});

test.describe("keyboard and screen readers", () => {
  test("the first Tab offers a skip link that jumps to the demo", async ({ page, isMobile }) => {
    test.skip(isMobile, "Phones have no Tab key.");
    await page.goto("/");
    await page.keyboard.press("Tab");
    const skip = page.getByRole("link", { name: "Skip to the demo" });
    await expect(skip).toBeFocused();
    await expect(skip).toBeVisible();
    await page.keyboard.press("Enter");
    await page.keyboard.press("Tab");
    await expect(page.getByLabel("Try it on a sample drive")).toBeFocused();
  });

  test("the search field shows a high-contrast focus ring", async ({ page }) => {
    await page.goto("/");
    const field = page.getByLabel("Try it on a sample drive");
    await field.focus();
    const style = await field.evaluate((element) => {
      const computed = getComputedStyle(element);
      return { outline: computed.outlineStyle, shadow: computed.boxShadow };
    });
    // The outline is transparent until high-contrast mode paints it.
    expect(style.outline).toBe("solid");
    // A pine edge (#0c3b2e) around the pink ring, so it stands out from white.
    expect(style.shadow).toContain("rgb(12, 59, 46)");
  });

  test("the placeholder is readable", async ({ page }) => {
    await page.goto("/");
    const field = page.getByLabel("Try it on a sample drive");
    await field.fill("");
    const ratio = await field.evaluate((element) => {
      const parse = (value: string) => value.match(/[\d.]+/g)!.map(Number);
      const [r, g, b, a = 1] = parse(getComputedStyle(element, "::placeholder").color);
      const opacity = Number(getComputedStyle(element, "::placeholder").opacity);
      const alpha = a * opacity;
      const blend = (channel: number) => channel * alpha + 255 * (1 - alpha);
      const lum = (channel: number) => {
        const c = channel / 255;
        return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
      };
      const l = 0.2126 * lum(blend(r!)) + 0.7152 * lum(blend(g!)) + 0.0722 * lum(blend(b!));
      return 1.05 / (l + 0.05);
    });
    expect(ratio).toBeGreaterThanOrEqual(4.5);
  });

  test("the results list has a name", async ({ page }) => {
    await page.goto("/");
    await expect(page.getByRole("list", { name: "Sample results" })).toBeVisible();
  });
});

test.describe("search engines and sharing", () => {
  test("has a title, description, canonical link and share images", async ({ page, request }) => {
    await page.goto("/");
    await expect(page).toHaveTitle("Seekvo: instant file search and cleanup for Windows");
    await expect(page.locator('meta[name="description"]')).toHaveAttribute(
      "content",
      /Windows app in development/,
    );
    await expect(page.locator('link[rel="canonical"]')).toHaveAttribute(
      "href",
      "https://seekvo.vercel.app",
    );
    for (const property of ["og:image", "twitter:image"]) {
      const selector = property.startsWith("og")
        ? `meta[property="${property}"]`
        : `meta[name="${property}"]`;
      const url = new URL((await page.locator(selector).getAttribute("content"))!);
      const image = await request.get(url.pathname + url.search);
      expect(image.status()).toBe(200);
      expect(image.headers()["content-type"]).toBe("image/png");
    }
  });

  test("describes the site with WebSite structured data", async ({ page }) => {
    await page.goto("/");
    const raw = await page.locator('script[type="application/ld+json"]').textContent();
    const data = JSON.parse(raw!);
    expect(data).toMatchObject({
      "@context": "https://schema.org",
      "@type": "WebSite",
      name: "Seekvo",
      url: "https://seekvo.vercel.app",
    });
  });

  test("serves robots.txt and a sitemap", async ({ request }) => {
    const robots = await request.get("/robots.txt");
    expect(robots.status()).toBe(200);
    const text = await robots.text();
    expect(text).toContain("Allow: /");
    expect(text).toContain("Sitemap: https://seekvo.vercel.app/sitemap.xml");

    const sitemap = await request.get("/sitemap.xml");
    expect(sitemap.status()).toBe(200);
    expect(await sitemap.text()).toContain("<loc>https://seekvo.vercel.app</loc>");
  });

  test("sends the security headers", async ({ request }) => {
    const response = await request.get("/");
    const headers = response.headers();
    expect(headers["x-content-type-options"]).toBe("nosniff");
    expect(headers["x-frame-options"]).toBe("DENY");
    expect(headers["referrer-policy"]).toBe("strict-origin-when-cross-origin");
    expect(headers["x-powered-by"]).toBeUndefined();
  });
});

test.describe("a missing page", () => {
  test("answers 404 with a way back home, and is kept out of search", async ({ page }) => {
    const response = await page.goto("/no-such-page");
    expect(response?.status()).toBe(404);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("There is no page here.");
    await expect(page.locator('meta[name="robots"]')).toHaveAttribute("content", /noindex/);
    await page.getByRole("link", { name: "Go to the home page" }).click();
    await expect(page).toHaveURL("/");
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(
      "Find any file on your PC before you finish typing.",
    );
  });
});
