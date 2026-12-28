import { Field } from "@base-ui/react/field";
import type { ComponentProps, ReactNode } from "react";

import { Icon } from "./Icon";

export const inputLook =
  "block min-h-(--control-m) w-full rounded-m border border-border-field bg-surface-field px-3 py-2 text-ink placeholder:text-ink-muted placeholder:opacity-100 enabled:hover:border-ink-muted focus-visible:outline-offset-0 disabled:cursor-not-allowed disabled:faded aria-invalid:border-cause aria-invalid:ring aria-invalid:ring-cause";

export type FieldWords = {
  label: string;
  /** Where the value came from, when the app filled it in. */
  guess?: string;
  hint?: string;
  /** What is wrong and how to fix it. Takes the place of the hint. */
  error?: string | null;
};

/** Stands behind what the app filled in, and says where it came from. */
export const GuessTag = ({ children }: { children: string }) => (
  <span className="ml-1.5 inline-block rounded-s border border-dashed border-border-field px-1.5 text-sm font-normal text-ink-muted">
    {children}
  </span>
);

/** The words around any input. */
export function FieldFrame({
  label,
  guess,
  hint,
  error,
  disabled = false,
  children,
}: FieldWords & { disabled?: boolean | undefined; children: ReactNode }) {
  return (
    <Field.Root invalid={Boolean(error)} disabled={disabled} className="flex flex-col gap-1">
      <Field.Label className="font-medium">
        {label}
        {guess ? <GuessTag>{guess}</GuessTag> : null}
      </Field.Label>
      {children}
      {error ? (
        <Field.Error match role="alert" className="flex items-start gap-1.5 text-sm text-cause">
          <span className="mt-0.5">
            <Icon name="warning" />
          </span>
          {error}
        </Field.Error>
      ) : null}
      {hint && !error ? (
        <Field.Description className="text-sm text-ink-muted">{hint}</Field.Description>
      ) : null}
    </Field.Root>
  );
}

type Props = FieldWords &
  Omit<ComponentProps<"input">, "ref" | "defaultValue" | "value"> & {
    value?: string;
    defaultValue?: string;
    /** More than one line, for longer text. */
    lines?: number;
  };

export function TextField({ label, guess, hint, error, lines, disabled, ...input }: Props) {
  return (
    <FieldFrame
      label={label}
      {...(guess === undefined ? {} : { guess })}
      {...(hint === undefined ? {} : { hint })}
      {...(error === undefined ? {} : { error })}
      disabled={disabled}
    >
      <Field.Control
        className={inputLook}
        {...(lines ? { render: <textarea rows={lines} /> } : {})}
        {...input}
      />
    </FieldFrame>
  );
}
