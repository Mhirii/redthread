import "./gallery.css";

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  createMemoryHistory,
  createRootRoute,
  createRouter,
  RouterContextProvider,
} from "@tanstack/react-router";
import { type ReactNode, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";

import { ApiFailure } from "../src/api/client";
import type { Session } from "../src/generated/Session";
import { followMotion } from "../src/state/motion";
import { showLastTheme, showTheme } from "../src/state/theme";
import { BoardLink } from "../src/ui/BoardLink";
import { Button } from "../src/ui/Button";
import { ChooseFiles, DropArea } from "../src/ui/DropArea";
import { useConfirm } from "../src/ui/Confirm";
import { Icon } from "../src/ui/Icon";
import { IconButton } from "../src/ui/IconButton";
import { List, ListRow } from "../src/ui/List";
import { Loading } from "../src/ui/Loading";
import { NamedRow } from "../src/ui/NamedRow";
import { NameDialog } from "../src/ui/NameDialog";
import { NameForm } from "../src/ui/NameForm";
import { Notice } from "../src/ui/Notice";
import { Password } from "../src/ui/Password";
import { Busy, ProgressBar } from "../src/ui/Progress";
import { RowLink } from "../src/ui/RowLink";
import { TextField } from "../src/ui/TextField";
import { PickMotion } from "../src/ui/PickMotion";
import { PickTheme } from "../src/ui/ThemeBox";
import { toast } from "../src/ui/toast";
import { Toaster } from "../src/ui/Toaster";
import { NewToken, TokensBox } from "../src/ui/TokensBox";
import { Drawings, Fanned, Files, PanelParts } from "./panel";
import { Asking, Reconciling, Reviewing, SayingWhy, Suggested } from "./suggestions";
import { Adding, Bar, Cards, Problems, Said, SmallParts, Threads, Ways } from "./board";
import { Slides, Ticking } from "./client";
import { Deleting } from "./deletion";
import { ReleaseAfterRelease } from "./releases";
import { ManyCards, Paragraphs, Picking, ReportFiles } from "./report";
import { Charts, ComparedRuns, Putting, Results, Slas, Trusting } from "./results";
import { FileRows, Guesses, Logs, Scripts } from "./run";
import { Tree, WhatWasRead } from "./script";
import { Searching } from "./search";
import { Symptoms } from "./symptom";

const queries = new QueryClient();

/** Links need one, and it leads nowhere. */
const router = createRouter({ routeTree: createRootRoute(), history: createMemoryHistory() });

function Part({ name, children }: { name: string; children: ReactNode }) {
  return (
    <section
      aria-label={name}
      className="grid gap-4 rounded-l border border-border-soft bg-surface-panel p-6"
    >
      <h2 className="title text-xl">{name}</h2>
      {children}
    </section>
  );
}

const Row = ({ children }: { children: ReactNode }) => (
  <div className="flex flex-wrap items-center gap-3">{children}</div>
);

/** Works for as long as nobody presses "Done", and counts how often it started. */
function Saving() {
  const [starts, setStarts] = useState(0);
  const [working, setWorking] = useState(false);
  return (
    <Row>
      <Button
        working={working}
        onClick={() => {
          setStarts(starts + 1);
          setWorking(true);
        }}
      >
        Save it
      </Button>
      <Button
        look="quiet"
        onClick={() => {
          setWorking(false);
        }}
      >
        Done
      </Button>
      <output>Started {starts} times</output>
    </Row>
  );
}

function Dialogs() {
  const { ask, dialog } = useConfirm();
  return (
    <Row>
      <Button
        onClick={(event) => {
          ask(
            event.currentTarget,
            {
              title: "Revoke this session?",
              consequence: "Firefox on Windows is logged out at once. Unsaved text there is lost.",
              keep: "Keep it",
              confirm: "Revoke",
            },
            () => {
              toast({ message: "Session revoked" });
            },
          );
        }}
      >
        Ask
      </Button>
      {dialog}
    </Row>
  );
}

/** Campaigns in their list, and the form and the dialog for a new one. */
function Names() {
  const [name, setName] = useState("Checkout Q3");
  const [isAsking, setIsAsking] = useState(false);
  return (
    <>
      <RouterContextProvider router={router}>
        <List label="Campaigns">
          <NamedRow
            name={name}
            title={<RowLink to="/about">{name}</RowLink>}
            detail="Someone may rename it"
            rename={async (next) => {
              await Promise.resolve();
              setName(next);
            }}
          />
          <NamedRow name="Black Friday" title="Black Friday" detail="Someone may only look" />
        </List>
      </RouterContextProvider>
      <NameForm
        label="Name of the campaign"
        submit="Create the campaign"
        working={false}
        error={null}
        onName={() => {}}
      />
      <NameForm
        label="Name of the project"
        submit="Create the project"
        now="Webshop"
        working={false}
        error={new ApiFailure("name_taken")}
        onName={() => {}}
      />
      <Row>
        <Button
          onClick={() => {
            setIsAsking(true);
          }}
        >
          New project
        </Button>
      </Row>
      {isAsking ? (
        <NameDialog
          title="New project"
          label="Name of the project"
          submit="Create the project"
          onName={async () => Promise.reject(new ApiFailure("name_taken"))}
          onClose={() => {
            setIsAsking(false);
          }}
        />
      ) : null}
    </>
  );
}

const token = (id: string, label: string, more: Partial<Session> = {}): Session => ({
  id,
  label,
  kind: "token",
  state: "active",
  current: false,
  created_at: "2026-03-01T10:00:00Z",
  last_used_at: "2026-03-02T10:00:00Z",
  approve: false,
  public_only: false,
  ...more,
});

function Tokens() {
  return (
    <>
      <TokensBox
        tokens={[
          token("1", "Laptop", { last_used_at: null }),
          token("2", "Night shift", { approve: true }),
          token("3", "Report writer", { public_only: true }),
          token("4", `The agent on the ${"very ".repeat(12)}old laptop in the meeting room`),
          token("5", "Lost laptop", { state: "revoked" }),
        ]}
      />
      <NewToken token={`redthread_${"0123456789abcdef".repeat(4)}`} onDone={() => {}} />
    </>
  );
}

function Gallery() {
  return (
    <main className="mx-auto grid max-w-200 gap-6 p-6">
      <h1 className="title on-board text-2xl">Components</h1>
      <section aria-label="BoardLink">
        <RouterContextProvider router={router}>
          <BoardLink to="/about">A link on the board</BoardLink>
        </RouterContextProvider>
      </section>
      <Part name="Theme">
        <PickTheme themes={["casebook", "clean", "detective"]} onChoose={showTheme} />
        <PickMotion />
      </Part>
      <Part name="Button">
        <Row>
          <Button look="main">Write report</Button>
          <Button>Recheck</Button>
          <Button look="quiet">Cancel</Button>
          <Button look="danger">Confirm root cause</Button>
          <Button>
            <Icon name="check" />
            With an icon
          </Button>
        </Row>
        <Row>
          <Button look="main" disabled>
            Off
          </Button>
          <Button look="main" working>
            Working
          </Button>
          <Button size="s">Small</Button>
          <Button look="main" size="l">
            Large
          </Button>
        </Row>
      </Part>
      <Part name="Working">
        <Saving />
      </Part>
      <Part name="IconButton">
        <Row>
          <IconButton icon="close" label="Close" />
          <IconButton icon="close" label="Close, off" disabled />
        </Row>
      </Part>
      <Part name="TextField">
        <TextField label="Empty" placeholder="Checkout Q3" />
        <TextField label="Filled" defaultValue="Checkout Q3" hint="The name on the report." />
        <TextField
          label="P90 limit"
          defaultValue="2s"
          error="Only a number, in seconds. For example 2"
        />
        <TextField label="Time" guess="read from the clock in the picture" defaultValue="14:38" />
        <TextField label="Goes on" defaultValue="Search nodes short on CPU" disabled />
        <TextField label="What it shows" lines={2} placeholder="Leave empty and the AI writes it" />
      </Part>
      <Part name="Password">
        <form
          className="grid gap-4"
          onSubmit={(event) => {
            event.preventDefault();
          }}
        >
          <Password label="Password" name="current" autoComplete="current-password" />
          <Password
            label="New password"
            name="new"
            autoComplete="new-password"
            error="The new password needs at least 12 characters."
          />
          <Row>
            <Button type="submit">Send</Button>
          </Row>
        </form>
      </Part>
      <Part name="Notice">
        <Notice
          tone="look"
          title="The Stress chart shows 14:50 to 15:02 as left out, and nothing explains it."
          actions={<Button size="s">Add one neutral sentence</Button>}
        >
          The client will ask.
        </Notice>
        <Notice
          tone="stopped"
          title="stress-2.jtl can't be read"
          actions={
            <>
              <Button size="s">Try again</Button>
              <Button size="s">Skip it</Button>
            </>
          }
        >
          Line 48,112 has 9 columns, the others have 17. Export it again from JMeter, or skip the
          file.
        </Notice>
        <Notice tone="news" title="The board moved on">
          3 cards changed since this was written.
        </Notice>
      </Part>
      <Part name="Progress">
        <ProgressBar label="stress-2.jtl" percent={62} />
        <Busy>Reading CPU, busiest node</Busy>
        <Loading words="Loading sessions" />
      </Part>
      <Part name="List">
        <List label="Files">
          <ListRow title="stress-2.jtl" detail="3.2 million rows" end="Read" />
          <ListRow title="old.jtl" detail="Replaced" end="Left out" past />
          <ListRow title="checkout.jmx" end={<Button size="s">Open</Button>} />
        </List>
      </Part>
      <Part name="Names">
        <Names />
      </Part>
      <Part name="Tokens">
        <Tokens />
      </Part>
      <Part name="Dialog">
        <Dialogs />
      </Part>
      <Part name="Searching a project">
        <RouterContextProvider router={router}>
          <Searching />
        </RouterContextProvider>
      </Part>
      <Part name="Deleting a project">
        <Deleting />
      </Part>
      <Part name="Toast">
        <Row>
          <Button
            onClick={() => {
              toast({ message: "Answer saved" });
            }}
          >
            It happened
          </Button>
          <Button
            onClick={() => {
              toast({
                message: "Ruled out",
                actions: [
                  {
                    label: "Undo",
                    run: () => {
                      toast({ message: "Undone" });
                    },
                  },
                ],
              });
            }}
          >
            It can be taken back
          </Button>
        </Row>
      </Part>
      <Part name="ScriptTree">
        <Tree />
      </Part>
      <Part name="What was read">
        <WhatWasRead />
      </Part>
      <Part name="On the board">
        <SmallParts />
      </Part>
      <Part name="Adding">
        <Adding />
      </Part>
      <Part name="In the opened card">
        <PanelParts />
      </Part>
      <Part name="Symptom">
        <Symptoms />
      </Part>
      <Part name="Drawing">
        <Drawings />
      </Part>
      <Part name="EvidenceFile">
        <Files />
      </Part>
      <Part name="Suggestions">
        <Suggested />
      </Part>
      <Part name="Asking">
        <Asking />
        <SayingWhy />
      </Part>
      <Part name="Reviewing">
        <Reviewing />
      </Part>
      <Part name="Reconcile">
        <Reconciling />
      </Part>
      <section aria-label="Fan" className="on-board">
        <Fanned />
      </section>
      <Part name="DropArea">
        <DropArea onFiles={() => {}} className="rounded-l p-4">
          <ChooseFiles onFiles={() => {}}>Choose files</ChooseFiles>
        </DropArea>
      </Part>
      <Part name="RunFileRow">
        <RouterContextProvider router={router}>
          <FileRows />
        </RouterContextProvider>
      </Part>
      <Part name="GuessedForYou">
        <Guesses />
      </Part>
      <Part name="LogBox">
        <Logs />
      </Part>
      <Part name="ScriptState">
        <Scripts />
      </Part>
      <Part name="RunChart, RunTimeline, RunStrip and Stats">
        <Charts />
      </Part>
      <Part name="Runs beside each other">
        <RouterContextProvider router={router}>
          <ComparedRuns />
        </RouterContextProvider>
      </Part>
      <Part name="Releases">
        <RouterContextProvider router={router}>
          <ReleaseAfterRelease />
        </RouterContextProvider>
      </Part>
      <Part name="RunResults">
        <Results />
      </Part>
      <Part name="SlaBox">
        <Slas />
      </Part>
      <Part name="PutOnBoard">
        <Putting />
      </Part>
      <Part name="ReportParagraph">
        <Paragraphs />
      </Part>
      <Part name="PickOne and LineWork">
        <Picking />
      </Part>
      <Part name="ReportFileDialog">
        <ReportFiles />
      </Part>
      <Part name="ShowManyDialog">
        <ManyCards />
      </Part>
      <Part name="Checkbox and hidden lines">
        <Ticking />
      </Part>
      <Part name="Slide">
        <Slides />
      </Part>
      <section aria-label="Trust" className="on-board min-w-0">
        <Trusting />
      </section>
      <section aria-label="TopBar" className="on-board min-w-0">
        <Bar />
      </section>
      <section aria-label="PageBar" className="on-board min-w-0">
        <RouterContextProvider router={router}>
          <Ways />
        </RouterContextProvider>
      </section>
      <section aria-label="Card" className="on-board">
        <Cards />
      </section>
      <section aria-label="Problem" className="on-board">
        <Problems />
      </section>
      <section aria-label="What the board says" className="on-board">
        <Said />
      </section>
      <section aria-label="Thread" className="on-board">
        <Threads />
      </section>
      <Toaster />
    </main>
  );
}

showLastTheme();
followMotion();
const root = document.getElementById("root");
if (!root) throw new Error("index.html has no #root element");
createRoot(root).render(
  <StrictMode>
    <QueryClientProvider client={queries}>
      <Gallery />
    </QueryClientProvider>
  </StrictMode>,
);
