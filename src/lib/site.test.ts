import { afterEach, describe, expect, it, vi } from "vitest";

afterEach(() => {
  vi.unstubAllEnvs();
  vi.resetModules();
});

async function load(siteUrl?: string) {
  if (siteUrl !== undefined) vi.stubEnv("SITE_URL", siteUrl);
  const site = await import("./site");
  const robots = (await import("../app/robots")).default;
  const sitemap = (await import("../app/sitemap")).default;
  return { site, robots, sitemap };
}

describe("site address", () => {
  it("defaults to the live address", async () => {
    vi.stubEnv("SITE_URL", undefined as unknown as string);
    const { site } = await load();
    expect(site.SITE_URL).toBe("https://seekvo.vercel.app");
  });

  it("can be set for another deployment, without a trailing slash", async () => {
    const { site, robots, sitemap } = await load("https://preview.example.com/");
    expect(site.SITE_URL).toBe("https://preview.example.com");
    expect(robots().sitemap).toBe("https://preview.example.com/sitemap.xml");
    expect(sitemap()[0]?.url).toBe("https://preview.example.com");
  });
});

describe("robots and sitemap", () => {
  it("lets every crawler in and points at the sitemap", async () => {
    const { robots } = await load("https://seekvo.vercel.app");
    expect(robots()).toEqual({
      rules: { userAgent: "*", allow: "/" },
      sitemap: "https://seekvo.vercel.app/sitemap.xml",
    });
  });

  it("lists the one page", async () => {
    const { sitemap } = await load("https://seekvo.vercel.app");
    expect(sitemap()).toEqual([
      { url: "https://seekvo.vercel.app", changeFrequency: "monthly", priority: 1 },
    ]);
  });
});

describe("structured data", () => {
  it("describes the site as a WebSite", async () => {
    const { site } = await load("https://seekvo.vercel.app");
    expect(JSON.parse(site.websiteJsonLd())).toEqual({
      "@context": "https://schema.org",
      "@type": "WebSite",
      name: "Seekvo",
      url: "https://seekvo.vercel.app",
      description: site.DESCRIPTION,
    });
  });

  it("cannot close the script tag it is written into", async () => {
    const { site } = await load("https://example.com/</script><script>alert(1)</script>");
    const json = site.websiteJsonLd();
    expect(json).not.toContain("<");
    expect(JSON.parse(json).url).toBe("https://example.com/</script><script>alert(1)</script>");
  });
});
