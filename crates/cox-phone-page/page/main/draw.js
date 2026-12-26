// Draws the whole page: every part of it that shows, from what the page
// holds now.

import { drawsWith } from "../kit/redraw.js";
import { chat } from "../kit/state.js";
import { telemetry } from "../kit/telemetry.js";
import { drawCommands } from "../regions/compose.js";
import { drawPush } from "../regions/push.js";
import { drawChat } from "../screens/chat.js";
import { drawHome } from "../screens/home.js";
import { drawDetails } from "../viewers/details.js";
import { drawQueue } from "../viewers/queue.js";
import { drawWakes } from "../viewers/wakes.js";

function draw() {
  const from = performance.now();
  drawPush();
  if (chat) drawChat();
  else drawHome();
  drawDetails();
  drawQueue();
  drawWakes();
  drawCommands();
  telemetry.drew(chat ? "chat" : "home", from, chat !== null && chat.came);
}

drawsWith(draw);

export { draw };
