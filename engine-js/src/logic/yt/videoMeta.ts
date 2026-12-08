// yt/videoMeta: what a ymix vote claims about a song (title, channel, duration, category, family
// safety, live, region), from InnerTube `player` cut down to those fields. Kotlin twin:
// yt/YtVideoMeta.kt.

import { onAccept } from "../../transport";
import { JsEngineErrorImpl, commandHandler } from "../../protocol/command";
import { hostLogger } from "../../protocol/logger";
import { innertubeJson } from "./innertube";
import { asString, get, isObj } from "./scan";
import type { WireVideoMeta } from "./wire";

const FIELD_MASK =
  "playabilityStatus(status,reason,desktopLegacyAgeGateReason)," +
  "videoDetails(videoId,title,author,channelId,lengthSeconds,isLive,isLiveContent,isUpcoming)," +
  "microformat.playerMicroformatRenderer(category,isFamilySafe,availableCountries,liveBroadcastDetails)";

function countriesOf(value: unknown): string[] | null {
  if (!Array.isArray(value)) return null;
  const countries: string[] = [];
  for (const entry of value) {
    if (typeof entry === "string" && entry !== "") countries.push(entry);
  }
  return countries.length > 0 ? countries : null;
}

/** The ymix server's reading of the same fields (`innerTubeMeta`): an upcoming or still-running
 *  broadcast counts as live, a finished one's recording does not. */
export function videoMetaOf(root: Record<string, unknown>, videoId: string): WireVideoMeta {
  const details = root["videoDetails"];
  if (!isObj(details) || details["videoId"] !== videoId) {
    const status = asString(get(root, "playabilityStatus", "status")) ?? "none";
    throw new JsEngineErrorImpl("player answered without videoDetails, status " + status, "E20166");
  }
  const micro = get(root, "microformat", "playerMicroformatRenderer");
  if (!isObj(micro)) throw new JsEngineErrorImpl("player answered without a microformat", "E20167");
  const playability = root["playabilityStatus"];
  const ageGated =
    isObj(playability) &&
    playability["status"] === "LOGIN_REQUIRED" &&
    (playability["desktopLegacyAgeGateReason"] !== undefined ||
      /age/i.test(asString(playability["reason"]) ?? ""));
  const broadcast = micro["liveBroadcastDetails"];
  const live =
    details["isLive"] === true ||
    details["isUpcoming"] === true ||
    (isObj(broadcast) && broadcast["isLiveNow"] === true) ||
    (details["isLiveContent"] === true && isObj(broadcast) && !broadcast["endTimestamp"]);
  const seconds = Number(asString(details["lengthSeconds"]) ?? "0");
  return {
    "title": asString(details["title"]) ?? "",
    "channel": asString(details["author"]) ?? "",
    "channelId": asString(details["channelId"]) ?? "",
    "durationMs": seconds > 0 ? seconds * 1000 : 0,
    "category": asString(micro["category"]) ?? "",
    "familySafe": micro["isFamilySafe"] !== false,
    "live": live,
    "countries": countriesOf(micro["availableCountries"]),
    "ageGated": ageGated,
  };
}

// {"videoId"} -> WireVideoMeta.
onAccept(
  "yt/videoMeta",
  commandHandler(async (src, out) => {
    const args = await src.readJsonObject();
    const videoId = asString(args["videoId"]);
    if (videoId === undefined || videoId === "")
      throw JsEngineErrorImpl.parse("yt/videoMeta needs videoId");
    const root = await innertubeJson(
      "player",
      { "videoId": videoId },
      hostLogger(args, "yt/videoMeta"),
      undefined,
      FIELD_MASK,
    );
    const p = out.writeObjectAsJson(
      videoMetaOf(root, videoId) as unknown as Record<string, unknown>,
    );
    if (p) await p;
  }),
);
