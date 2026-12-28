import { useQueryClient } from "@tanstack/react-query";

import { api } from "../api";
import { campaignQuery } from "../api/queries";
import type { Campaign } from "../generated/Campaign";
import { text } from "../text/en";
import { SlaBox } from "./SlaBox";

/** The limits of a real campaign. Those of the last one don't count until someone saves them. */
export function CampaignSla({ campaign: { id, sla } }: { campaign: Campaign }) {
  const queries = useQueryClient();
  const from = sla?.from ?? text.results.sla.earlier;
  return (
    <SlaBox
      sla={sla?.confirmed ? sla.rules : null}
      {...(sla && !sla.confirmed ? { last: { campaign: from, sla: sla.rules } } : {})}
      onChange={async (rules) => {
        queries.setQueryData(campaignQuery(id).queryKey, await api.saveSla(id, rules));
      }}
      onRead={async (yaml) => api.readSla(id, { text: yaml })}
    />
  );
}
