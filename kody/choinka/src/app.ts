// The Kody app of @tomiwu/choinka. The board connects to `/ws/board` (two-way, no sign-in).
// The relay logic is in ./logic/ and the Kody glue is in ./host.ts.
import { relay } from "./host.ts";

interface RealtimeEvent {
  event: "connect" | "message" | "disconnect";
  facet?: string;
  message?: { text?: string };
}

// A status frame from the board is a text message. The relay saves it. It sends no answer.
export async function handleRealtimeEvent(payload: RealtimeEvent): Promise<never[]> {
  if (payload.event === "message" && typeof payload.message?.text === "string") {
    await relay.onBoardMessage(payload.message.text);
  }
  return [];
}

// Fetch handler: a short text for a browser. The socket is `/ws/board`.
export default {
  fetch(request: Request): Response {
    const path = new URL(request.url).pathname;
    return path === "/" ? new Response("choinka relay\n") : new Response("not found\n", { status: 404 });
  },
};
