/* How a button looks, also for the loading screen, which comes before React. */
const looks = {
  main: "border-action bg-action font-semibold text-on-action enabled:hover:action-hover enabled:active:action-press",
  plain: "border-border-control font-medium enabled:hover:tint-hover enabled:active:tint-press",
  quiet: "border-transparent font-medium enabled:hover:tint-hover enabled:active:tint-press",
  danger:
    "border-danger bg-danger font-semibold text-on-danger enabled:hover:danger-hover enabled:active:danger-press",
};
const sizes = {
  s: "min-h-(--control-s) px-3",
  m: "min-h-(--control-m) px-3",
  l: "min-h-(--control-l) px-6",
};

export type ButtonLook = keyof typeof looks;
export type ButtonSize = keyof typeof sizes;

export const buttonLook = (look: ButtonLook, size: ButtonSize) =>
  `relative inline-flex items-center justify-center rounded-m border whitespace-nowrap transition-colors duration-(--speed-fast) ${sizes[size]} ${looks[look]}`;
