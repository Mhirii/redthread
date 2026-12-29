import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";

import { api } from "../api";
import { ApiFailure } from "../api/client";
import { passwordChange } from "../api/forms";
import { sessionsQuery } from "../api/queries";
import { text } from "../text/en";
import { boxLook } from "./box";
import { Button } from "./Button";
import { ErrorNotice, whatWentWrong } from "./Notice";
import { Password } from "./Password";
import { toast } from "./toast";

/** The field an error is about, by its name. */
function wrongField(error: Error | null) {
  if (!(error instanceof ApiFailure)) return null;
  if (error.code === "wrong_password") return "current";
  return error.code === "weak_password" ? "new" : null;
}

const words = text.password;

function Fields({ onClose }: { onClose: () => void }) {
  const box = useRef<HTMLFormElement>(null);
  const queries = useQueryClient();
  const change = useMutation({
    mutationFn: api.changePassword,
    // It also ends the other sessions.
    onSuccess: () => queries.invalidateQueries(sessionsQuery),
  });
  const wrong = wrongField(change.error);
  const errorOf = (field: string) =>
    change.error && wrong === field ? whatWentWrong(change.error) : null;
  useEffect(() => {
    box.current?.querySelector("input")?.focus();
  }, []);
  return (
    <form
      ref={box}
      aria-labelledby="change-password"
      className="flex flex-col gap-5"
      onSubmit={(event) => {
        event.preventDefault();
        if (change.isPending) return;
        const form = event.currentTarget;
        change.mutate(passwordChange(new FormData(form)), {
          onSuccess: () => {
            toast({ message: words.done });
            onClose();
          },
          onError: (error) => {
            const field = form.elements.namedItem(wrongField(error) ?? "");
            if (field instanceof HTMLInputElement) field.focus();
          },
        });
      }}
    >
      <div className="flex max-w-80 flex-col gap-5">
        <Password
          label={words.current}
          error={errorOf("current")}
          name="current"
          autoComplete="current-password"
          required
        />
        <Password
          label={words.new}
          hint={words.hint}
          error={errorOf("new")}
          name="new"
          autoComplete="new-password"
          required
        />
      </div>
      <ErrorNotice error={wrong ? null : change.error} />
      <div className="flex gap-2">
        <Button type="submit" working={change.isPending}>
          {words.submit}
        </Button>
        <Button look="quiet" disabled={change.isPending} onClick={onClose}>
          {words.cancel}
        </Button>
      </div>
    </form>
  );
}

/** The password, which is asked for only when someone wants another one. */
export function ChangePasswordForm() {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLElement>(null);
  const wasOpen = useRef(false);
  useEffect(() => {
    // What had the focus is gone.
    if (wasOpen.current && !open) box.current?.querySelector("button")?.focus();
    wasOpen.current = open;
  }, [open]);
  return (
    <section
      ref={box}
      aria-labelledby="change-password"
      className={`flex flex-col gap-5 ${boxLook}`}
    >
      <div className="flex items-center justify-between gap-3">
        <h2 id="change-password" className="title text-xl">
          {words.title}
        </h2>
        {open ? null : (
          <Button
            onClick={() => {
              setOpen(true);
            }}
          >
            {words.submit}
          </Button>
        )}
      </div>
      {open ? (
        <Fields
          onClose={() => {
            setOpen(false);
          }}
        />
      ) : null}
    </section>
  );
}
