// A plain button would be skipped by Safari's Tab key.
import { Button } from "@base-ui/react/button";
import { Field } from "@base-ui/react/field";
import { useEffect, useRef, useState } from "react";

import { text } from "../text/en";
import { Icon } from "./Icon";
import { FieldFrame, type FieldWords, inputLook } from "./TextField";
import { Tooltip } from "./Tooltip";

type Props = FieldWords & {
  name: string;
  autoComplete: "current-password" | "new-password";
  required?: boolean;
};

export function Password({ name, autoComplete, required = false, ...words }: Props) {
  const [shown, setShown] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  // A password sent as plain text could end up in the browser's list of earlier entries.
  useEffect(() => {
    const form = input.current?.form;
    const hide = () => {
      setShown(false);
    };
    form?.addEventListener("submit", hide);
    form?.addEventListener("reset", hide);
    return () => {
      form?.removeEventListener("submit", hide);
      form?.removeEventListener("reset", hide);
    };
  }, []);
  return (
    <FieldFrame {...words}>
      <div className="relative">
        <Field.Control
          ref={input}
          type={shown ? "text" : "password"}
          name={name}
          autoComplete={autoComplete}
          autoCapitalize="none"
          spellCheck={false}
          required={required}
          className={`${inputLook} pr-12`}
        />
        <Tooltip words={text.fields.showPassword}>
          <Button
            aria-label={text.fields.showPassword}
            aria-pressed={shown}
            className="absolute top-0 right-0 inline-grid size-(--control-m) cursor-pointer place-items-center rounded-m hover:tint-hover"
            onClick={() => {
              setShown(!shown);
            }}
          >
            <Icon name="eye" size={18} />
          </Button>
        </Tooltip>
      </div>
    </FieldFrame>
  );
}
