import { cleanup, render, screen, within } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, beforeEach, expect, test } from "vitest";
import type { BackupStatus } from "./api";
import Dashboard from "./Dashboard.svelte";
import { FakeSocket, installFakes, removeFakes } from "./testing";

beforeEach(installFakes);
afterEach(() => {
  cleanup();
  removeFakes();
});

async function serverShows(backups: BackupStatus) {
  const home = {
    devices: [],
    automations: [],
    scenes: [],
    place: null,
    alerts: false,
    backups,
  };
  FakeSocket.latest.onmessage!({ data: JSON.stringify(home) });
  await tick();
}

const section = () => within(screen.getByRole("region", { name: "Backups" }));
const text = () =>
  section()
    .getAllByRole("paragraph")
    .map((paragraph) => paragraph.textContent);

test("a backup of the home as it is now can always be downloaded", async () => {
  render(Dashboard);
  await serverShows({ drive: false, lastGood: null, lastFailure: null });

  const link = section().getByRole("link", { name: "Download a backup now" });
  expect(link.getAttribute("href")).toBe("/api/backups/download");
  expect(link.hasAttribute("download")).toBe(true);
});

test("a home without a drive says nightly backups are to be set up", async () => {
  render(Dashboard);
  await serverShows({ drive: false, lastGood: null, lastFailure: null });

  expect(text()).toEqual([
    "Nightly backups are not set up yet: the installation guide says how to keep them on a USB drive.",
  ]);
});

test("the day of the last nightly backup is shown", async () => {
  render(Dashboard);
  await serverShows({ drive: true, lastGood: "2026-12-22", lastFailure: null });

  expect(text()).toEqual([
    "Every night at 03:00, the home is backed up to the USB drive.",
    "Last backup: 2026-12-22.",
  ]);
  expect(section().queryByRole("alert")).toBeNull();
});

test("a home not backed up yet says when it will be", async () => {
  render(Dashboard);
  await serverShows({ drive: true, lastGood: null, lastFailure: null });

  expect(text()).toEqual([
    "Every night at 03:00, the home is backed up to the USB drive.",
    "No backup yet.",
  ]);
});

test("a failed backup is told with its reason and the last good one", async () => {
  render(Dashboard);
  const reason = "its folder is missing. Is the USB drive plugged in?";
  await serverShows({
    drive: true,
    lastGood: "2026-12-21",
    lastFailure: { at: 0, reason },
  });

  expect(section().getByRole("alert").textContent).toBe(
    `The last nightly backup failed: ${reason}`,
  );
  expect(text()).toEqual([
    "Every night at 03:00, the home is backed up to the USB drive.",
    "Last backup: 2026-12-21.",
  ]);
});

test("a home that says nothing of backups shows them as not set up", async () => {
  render(Dashboard);
  FakeSocket.latest.onmessage!({
    data: JSON.stringify({ devices: [], automations: [], scenes: [] }),
  });
  await tick();

  expect(text()).toEqual([
    "Nightly backups are not set up yet: the installation guide says how to keep them on a USB drive.",
  ]);
});
