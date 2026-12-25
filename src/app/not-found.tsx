import type { Metadata } from "next";
import Link from "next/link";

export const metadata: Metadata = {
  title: "Page not found: Seekvo",
};

export default function NotFound() {
  return (
    <>
      <header className="top wrap">
        <p className="wordmark">Seekvo</p>
      </header>
      <main id="main" className="wrap missing">
        <h1>There is no page here.</h1>
        <p>
          The address may have a typo, or the page may have moved. Everything about Seekvo is on
          the home page.
        </p>
        <Link className="button" href="/">
          Go to the home page
        </Link>
      </main>
    </>
  );
}
