// Standalone entry for the Freestyle preview: the same component as /freestyle
// in apps/web, without the Next.js app around it, so it can ship as one small
// Cloudflare Worker.
import { createRoot } from "react-dom/client";
import { FreestyleStudio } from "@/components/freestyle/freestyle-studio";
import "./styles.css";

const root = document.getElementById("root");
if (root) createRoot(root).render(<FreestyleStudio />);
