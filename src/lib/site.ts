/** Facts about the site that the layout, robots, sitemap and structured data all use. */

/** The site's address, without a trailing slash. Set SITE_URL for another deployment. */
export const SITE_URL = (process.env.SITE_URL || "https://seekvo.vercel.app").replace(/\/+$/, "");

export const SITE_NAME = "Seekvo";

export const TITLE = "Seekvo: instant file search and cleanup for Windows";

export const DESCRIPTION =
  "Seekvo is a Windows app in development. It finds any file as you type, shows where your disk space went, clears duplicate files and tidies folders with AI that runs on your own PC.";

/**
 * JSON-LD describing the site, ready to put inside a script tag. Search engines use a WebSite
 * entry for the site name in results. `<` is escaped so the text can never end the tag early.
 */
export function websiteJsonLd(): string {
  const data = {
    "@context": "https://schema.org",
    "@type": "WebSite",
    name: SITE_NAME,
    url: SITE_URL,
    description: DESCRIPTION,
  };
  return JSON.stringify(data).replace(/</g, "\\u003c");
}
