import type { ComponentPropsWithoutRef } from "react";

const overlays = {
  settings: "fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-4 backdrop-blur-xs",
  preview: "fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-6",
  image: "fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-6",
};

type ModalProps = Omit<ComponentPropsWithoutRef<"div">, "className"> & {
  variant: keyof typeof overlays;
};

export function Modal({ variant, ...props }: ModalProps) {
  return <div className={overlays[variant]} {...props} />;
}
