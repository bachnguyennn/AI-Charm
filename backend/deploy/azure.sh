#!/usr/bin/env bash
# Puts the server on Azure Container Apps (Express) and prepares the firmware build.
#
# It creates things in YOUR accounts, so read docs/DEPLOYMENT.md first. Nobody runs it
# automatically.
#
# Before: `az login` with the student subscription, a Cloudflare account on the free
# plan without a payment method, a D1 database, and a token that may only use
# "Workers AI: Read" and "D1: Edit".
set -euo pipefail

: "${BMO_IMAGE:?the image with its sha256 digest}"
: "${CLOUDFLARE_ACCOUNT_ID:?}" "${BMO_D1:?the ID of the database}"
REGION=${REGION:-canadacentral}
CPU=${CPU:-4.0}
MEMORY=${MEMORY:-8.0Gi}
LIMIT=${BMO_MONTHLY_VCPU_SECONDS:-140000}
LOCAL="$(cd "$(dirname "$0")/.." && pwd)/.local"
ROOT_URL=https://cacerts.digicert.com/DigiCertGlobalRootG2.crt
ROOT_SHA256=cb3ccbb76031e5e0138f8dd39a23f9de47ffc35e43c1144cea27d46a5ab1cb5f

[[ $BMO_IMAGE == *@sha256:* ]] || { echo "BMO_IMAGE needs its digest." >&2; exit 1; }
[[ $LIMIT =~ ^[1-9][0-9]{0,5}$ && $LIMIT -le 140000 ]] || {
    echo "BMO_MONTHLY_VCPU_SECONDS must be from 1 to 140000." >&2
    exit 1
}
[[ ! -e $LOCAL/cloud.env ]] || { echo "$LOCAL/cloud.env exists already." >&2; exit 1; }

# A paid subscription would go on after the free grant. This one stops instead.
subscription=$(az account show --query id -o tsv)
# Somebody can choose another subscription while this runs.
# Git Bash would turn IDs like /subscriptions/... into Windows paths.
az() { MSYS_NO_PATHCONV=1 command az "$@" --subscription "$subscription"; }
offer=$(command az rest --method get --url \
    "https://management.azure.com/subscriptions/$subscription?api-version=2022-12-01" \
    --query "[subscriptionPolicies.quotaId, subscriptionPolicies.spendingLimit]" -o tsv | xargs)
[[ $offer == AzureForStudents*" On" ]] || {
    echo "Not an Azure for Students subscription with a spending limit: $offer" >&2
    exit 1
}

# A broken extension should show now and not halfway.
[[ $(az containerapp env create --help) == *environment-mode* ]] || {
    echo "The containerapp extension does not work or is too old." >&2
    exit 1
}

# Everything that can fail on this computer comes before anything is created.
umask 077
mkdir -p "$LOCAL"
curl -sSf -o "$LOCAL/cloud-ca.der" "$ROOT_URL"
echo "$ROOT_SHA256  $LOCAL/cloud-ca.der" | sha256sum -c --quiet -

read -rsp "Cloudflare API token: " token; echo
random() { openssl rand -hex "$1"; }
secret=$(random 24)
talk_key=$(openssl rand -base64 32 | tr '+/' '-_')
# Nobody can guess this name, so strangers cannot wake the server.
app="bmo-$(random 8)"
# Its own group, so that cleaning up never touches anything else.
GROUP=$app

# The server never creates its counters itself: without them it refuses to work.
here="$(dirname "$0")"
body=$(tr -s '[:space:]' ' ' < "$here/tables.sql")
curl -sSf -o /dev/null -K - --json "{\"sql\": \"$body\"}" <<END
url = "https://api.cloudflare.com/client/v4/accounts/$CLOUDFLARE_ACCOUNT_ID/d1/database/$BMO_D1/query"
header = "Authorization: Bearer $token"
END

group="/subscriptions/$subscription/resourceGroups/$GROUP"
cat > "$LOCAL/undo-$app.sh" <<END
#!/usr/bin/env bash
# Deletes everything that azure.sh created in Azure. The role must go before its group.
export MSYS_NO_PATHCONV=1
az role assignment delete --role "$app stops itself" --scope "$group" \\
    --subscription "$subscription"
az role definition delete --name "$app stops itself" --custom-role-only --scope "$group" \\
    --subscription "$subscription"
az group delete --name $GROUP --yes --subscription "$subscription" && rm -f "$LOCAL/cloud.env"
END
az group create --name $GROUP --location "$REGION" --output none
trap 'echo "Failed. Everything in Azure is deleted again." >&2; bash "$LOCAL/undo-$app.sh"' EXIT
az containerapp env create --name bmo --resource-group $GROUP --location "$REGION" \
    --environment-mode express --logs-destination none --output none

# The app may stop itself when its free time is used up, and nothing else.
app_id="$group/providers/Microsoft.App/containerApps/$app"
read -r identity client principal < <(az identity create --name bmo --resource-group $GROUP \
    --location "$REGION" --query "[id, clientId, principalId]" -o tsv | xargs)
az role definition create --output none --role-definition "{\"Name\": \"$app stops itself\",
    \"Description\": \"\", \"AssignableScopes\": [\"$group\"],
    \"Actions\": [\"Microsoft.App/containerApps/stop/action\"]}"

# A new role is not known everywhere at once.
for try in 1 2 3 4 5 6; do
    az role assignment create --assignee-object-id "$principal" --output none \
        --assignee-principal-type ServicePrincipal --role "$app stops itself" \
        --scope "$group" && break
    [[ $try != 6 ]] || exit 1
    sleep "${PAUSE:-10}"
done

name=$(az containerapp create --name "$app" --resource-group $GROUP --environment bmo \
    --image "$BMO_IMAGE" --cpu "$CPU" --memory "$MEMORY" \
    --ingress external --target-port 8080 --min-replicas 0 --max-replicas 1 \
    --user-assigned "$identity" \
    --secrets "token=$token" "secret=$secret" "talk=$talk_key" \
    --env-vars CLOUDFLARE_API_TOKEN=secretref:token DEVICE_SECRET=secretref:secret \
    BMO_TALK_KEY=secretref:talk CLOUDFLARE_ACCOUNT_ID="$CLOUDFLARE_ACCOUNT_ID" \
    BMO_D1="$BMO_D1" BMO_PROCESSORS="$CPU" BMO_THREADS="${CPU%.*}" TZ=America/Toronto \
    BMO_APP_ID="$app_id" AZURE_CLIENT_ID="$client" \
    BMO_MONTHLY_VCPU_SECONDS="$LIMIT" \
    --query properties.configuration.ingress.fqdn --output tsv)

cat > "$LOCAL/cloud.env" <<END
BMO_SERVER_NAME=$name
BMO_SERVER_PORT=443
BMO_DEVICE_SECRET=$secret
BMO_CA_FILE=cloud-ca.der
END
trap - EXIT
echo "Done. Build the firmware with BMO_SETTINGS=cloud.env."
echo "You are finished. Only if you ever want to DELETE the server again, use Git Bash:"
echo "    bash '$LOCAL/undo-$app.sh'"
