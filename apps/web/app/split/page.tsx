import { Studio } from "./studio";

export const metadata = { title: "Split & transcribe · wav0" };

export default function SplitPage() {
	return (
		<main className="h-dvh overflow-auto">
			<div className="h-full min-w-[1050px]">
				<Studio />
			</div>
		</main>
	);
}
