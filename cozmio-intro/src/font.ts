import { delayRender, continueRender, staticFile } from "remotion";

// Load the Inter variable font directly via the FontFace API so each
// render worker waits for the font before painting. This avoids both:
//  - @remotion/fonts deadlocks under high concurrency
//  - Webpack treating url("/...") as a module import
const fontUrl = staticFile("fonts/InterVariable.woff2");

if (typeof document !== "undefined") {
  const handle = delayRender("Loading Inter font");
  const face = new FontFace("Inter", `url("${fontUrl}") format("woff2")`, {
    weight: "100 900",
    style: "normal",
    display: "block",
  });
  face
    .load()
    .then((loaded) => {
      // Adding to the document FontFaceSet activates the font for all
      // subsequent CSS queries.
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      (document as any).fonts.add(loaded);
      continueRender(handle);
    })
    .catch((err) => {
      // If the font fails, continue rendering with the system fallback
      // rather than blocking forever.
      // eslint-disable-next-line no-console
      console.error("Inter font load failed:", err);
      continueRender(handle);
    });
}
