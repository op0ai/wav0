"use client";
import dynamic from "next/dynamic";

// Track state is hydrated from this browser's storage.
export const Studio = dynamic(
	() => import("@/components/daw/daw-container").then((m) => m.DAWContainer),
	{ ssr: false },
);
