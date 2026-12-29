/* The first small piece. It shows what is going on while the rest arrives, so it can't use React. */
import "./main.css";

import { followMotion } from "./state/motion";
import { showLastTheme } from "./state/theme";
import { failLoading, showLoading } from "./ui/drawLoading";
import { text } from "./text/en";

async function start() {
  showLastTheme();
  followMotion();
  showLoading(text.loading.app);
  try {
    const { open } = await import("./main");
    await open();
  } catch (error) {
    failLoading();
    // The browser's console is the only place that can say why.
    reportError(error);
  }
}
void start();
