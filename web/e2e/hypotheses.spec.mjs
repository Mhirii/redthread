/* A cause that a rule suggests, on a real board. */
import { readFileSync } from "node:fs";
import path from "node:path";

import {
  button,
  choose,
  expect,
  expectAccessible,
  fillFrom,
  openRun,
  test,
  text,
} from "./fixtures.mjs";

const { put, sla } = text.results;
const { gateway } = text.incidents.hypotheses;

const file = (name, change = (content) => content) => ({
  name,
  mimeType: "text/plain",
  buffer: Buffer.from(
    change(
      readFileSync(path.join(process.env.E2E_SCENARIOS, "login-cascade", name)).toString("utf8"),
    ),
  ),
});
const behindGateway = (rows) => rows.replaceAll(/,500,(?=[A-Z])/g, ",504,");

test("logins that end with 504 suggest a gateway, with the reason", async ({ page, email }) => {
  test.slow();
  await openRun(page, email);
  await fillFrom(page, file("slas.yaml"));
  await expect(page.getByText(sla.filled)).toBeVisible();
  await button(page, sla.save).click();
  await expect(button(page, sla.changeSla)).toBeVisible();
  await choose(page, file("results.jtl", behindGateway), file("script.jmx"));
  await expect(page.getByText(put.ready)).toBeVisible({ timeout: 60_000 });
  await button(page, put.button).click();
  const cards = page.locator(".react-flow .card");
  await expect(cards).toHaveCount(2);
  await cards.filter({ hasText: gateway.title }).click();
  const panel = page.locator(".side-panel");
  await expect(panel.getByText(/ended with 504/)).toHaveCount(1);
  await expect(panel.getByText(gateway.settles)).toBeVisible();
  await expect(panel.getByText(text.board.states.suggestedByRedthread)).toBeVisible();
  await expectAccessible(page);
  const accept = panel.getByRole("button", { name: text.board.review.accept });
  await accept.click();
  await expect(accept).toHaveCount(0);
  await expect(panel.getByRole("listitem").filter({ hasText: "Login fails" })).toBeVisible();
  // Beside the open panel, one of them is out of sight and isn't drawn.
  await panel.getByRole("button", { name: text.board.panel.close, exact: true }).click();
  await button(page, text.board.fit).click();
  await expect(cards).toHaveCount(2);
});
