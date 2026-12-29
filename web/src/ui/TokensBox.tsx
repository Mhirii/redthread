import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";

import { api } from "../api";
import { sessionsQuery } from "../api/queries";
import type { Session } from "../generated/Session";
import { fill, text } from "../text/en";
import { when } from "../text/when";
import { boxLook } from "./box";
import { Button } from "./Button";
import { Checkbox } from "./Checkbox";
import { useConfirm } from "./Confirm";
import { List, ListRow } from "./List";
import { NameForm } from "./NameForm";
import { ErrorNotice } from "./Notice";
import { Select } from "./Select";
import { TextField } from "./TextField";
import { toast } from "./toast";
import { Toggle } from "./Toggle";

const words = text.tokens;

type Ask = ReturnType<typeof useConfirm>["ask"];

function aboutToken({ last_used_at, created_at, public_only }: Session): string {
  const created = when(created_at);
  const parts = [
    last_used_at
      ? fill(words.used, { lastUsed: when(last_used_at), created })
      : fill(words.neverUsed, { created }),
  ];
  if (public_only) parts.push(words.publicOnly);
  return parts.join(" ");
}

function TokenRow({ token, ask }: { token: Session; ask: Ask }) {
  const queries = useQueryClient();
  const onSettled = async () => queries.invalidateQueries(sessionsQuery);
  const revoke = useMutation({
    mutationFn: api.revokeToken,
    onSuccess: () => {
      toast({ message: words.revokeDone });
    },
    onSettled,
  });
  const change = useMutation({
    mutationFn: async (approve: boolean) => api.letTokenApprove(token.id, approve),
    onSettled,
  });
  const active = token.state === "active";
  const error = revoke.error ?? change.error;
  return (
    <ListRow
      title={token.label}
      detail={aboutToken(token)}
      end={
        active ? (
          <Button
            size="s"
            aria-label={fill(words.revokeName, { name: token.label })}
            working={revoke.isPending}
            onClick={(event) => {
              ask(
                event.currentTarget,
                {
                  title: words.revokeTitle,
                  consequence: fill(words.revokeConsequence, { name: token.label }),
                  keep: words.revokeKeep,
                  confirm: words.revoke,
                },
                () => {
                  revoke.mutate(token.id);
                },
                // The button goes away, and the row stays.
                event.currentTarget.closest("li"),
              );
            }}
          >
            {words.revoke}
          </Button>
        ) : (
          text.sessions.states[token.state]
        )
      }
      below={
        active && (!token.public_only || error) ? (
          <div className="flex flex-col gap-3">
            {/* A client can't accept anything, and neither can this one. */}
            {token.public_only ? null : (
              <Toggle
                label={words.approve}
                hint={words.approveHint}
                on={change.isPending ? change.variables : token.approve}
                onChange={(approve) => {
                  if (!change.isPending) change.mutate(approve);
                }}
              />
            )}
            <ErrorNotice error={error} />
          </div>
        ) : null
      }
      past={!active}
    />
  );
}

/** Where this server is. Agents are answered below it, at /mcp. */
const address = () => window.location.origin;

const json = (settings: object) => JSON.stringify(settings, null, 2);

/** What each agent takes, in the form that its own documentation gives. */
const setups = {
  claude: (url: string, bearer: string) =>
    `claude mcp add --transport http --scope user redthread ${url} --header "Authorization: ${bearer}"`,
  cursor: (url: string, bearer: string) =>
    json({ mcpServers: { redthread: { url, headers: { Authorization: bearer } } } }),
  vscode: (url: string, bearer: string) =>
    json({ servers: { redthread: { type: "http", url, headers: { Authorization: bearer } } } }),
  codex: (url: string, bearer: string) =>
    `[mcp_servers.redthread]\nurl = "${url}"\nhttp_headers = { Authorization = "${bearer}" }\n`,
};
type Agent = keyof typeof setups;
const AGENTS: readonly Agent[] = ["claude", "cursor", "vscode", "codex"];
const agents = AGENTS.map((value) => ({ value, name: words.agents[value].name }));

/** A token right after it was made, which is the only time that anyone sees it. */
export function NewToken({ token, onDone }: { token: string; onDone: () => void }) {
  const [agent, setAgent] = useState<Agent>("claude");
  const box = useRef<HTMLDivElement>(null);
  const select = () => {
    box.current?.querySelector("input")?.select();
  };
  useEffect(select, []);
  const copy = async (what: string, message: string) => {
    try {
      await navigator.clipboard.writeText(what);
      toast({ message });
    } catch {
      // Without HTTPS, a browser gives no page its clipboard.
      select();
    }
  };
  return (
    <div ref={box} className="flex flex-col gap-4">
      <TextField
        label={words.token}
        hint={words.once}
        value={token}
        readOnly
        autoComplete="off"
        spellCheck={false}
      />
      <div>
        <p className="font-medium">{words.connect}</p>
        <p className="mt-1 text-ink-muted wrap-anywhere">
          {fill(words.address, { address: address() })}
        </p>
      </div>
      <Select field label={words.agent} options={agents} chosen={agent} onChoose={setAgent} />
      <p className="text-ink-muted wrap-anywhere">{words.agents[agent].hint}</p>
      <p className="text-ink-muted wrap-anywhere">{words.forFiles}</p>
      <div className="flex flex-wrap gap-2">
        <Button
          look="main"
          onClick={() => {
            const made = setups[agent](`${address()}/mcp`, `Bearer ${token}`);
            void copy(made, words.setupCopied);
          }}
        >
          {words.copySetup}
        </Button>
        <Button onClick={() => void copy(token, words.copied)}>{words.copy}</Button>
        <Button onClick={onDone}>{words.done}</Button>
      </div>
    </div>
  );
}

function CreateToken() {
  const queries = useQueryClient();
  const [open, setOpen] = useState(false);
  const [publicOnly, setPublicOnly] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const create = useMutation({
    mutationFn: async (name: string) => api.createToken(name, publicOnly),
    onSuccess: () => queries.invalidateQueries(sessionsQuery),
    // It is nowhere but on the screen.
    gcTime: 0,
  });
  const close = () => {
    setOpen(false);
    setPublicOnly(false);
    create.reset();
  };
  const wasOpen = useRef(false);
  useEffect(() => {
    // What had the focus is gone.
    if (wasOpen.current && !open) box.current?.querySelector("button")?.focus();
    wasOpen.current = open;
  }, [open]);
  const content = () => {
    if (create.data) return <NewToken token={create.data.token} onDone={close} />;
    if (open) {
      return (
        <NameForm
          label={words.name}
          submit={words.create}
          working={create.isPending}
          error={create.error}
          onName={(name) => {
            create.mutate(name);
          }}
          onCancel={close}
          cancel={words.cancel}
        >
          <Checkbox
            label={words.onlyPublic}
            hint={words.onlyPublicHint}
            ticked={publicOnly}
            onChange={setPublicOnly}
          />
        </NameForm>
      );
    }
    return (
      <div>
        <Button
          onClick={() => {
            setOpen(true);
          }}
        >
          {words.new}
        </Button>
      </div>
    );
  };
  return <div ref={box}>{content()}</div>;
}

/** The AI agents that work for this person. */
export function TokensBox({ tokens }: { tokens: Session[] }) {
  const { ask, dialog } = useConfirm();
  return (
    <section aria-labelledby="tokens" className={`flex flex-col gap-4 ${boxLook}`}>
      <div>
        <h2 id="tokens" className="title text-xl">
          {words.title}
        </h2>
        <p className="mt-1 text-ink-muted">{words.intro}</p>
      </div>
      {tokens.length > 0 ? (
        <List label={words.title}>
          {tokens.map((token) => (
            <TokenRow key={token.id} token={token} ask={ask} />
          ))}
        </List>
      ) : null}
      {dialog}
      <CreateToken />
    </section>
  );
}
