import type { Metadata } from "next";
import { FreestyleStudio } from "@/components/freestyle/freestyle-studio";

export const metadata: Metadata = {
	title: "Freestyle — WAV0",
	description: "Loop a beat, rap over it, and reshape it by talking to it.",
};

export default function FreestylePage() {
	return <FreestyleStudio />;
}
