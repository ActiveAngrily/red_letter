#!/usr/bin/env python3
"""Publish a fictional reader sample into an empty, disposable Compose project.

Usage: READER_PORT=... PUBLISHER_PORT=... python3 backend/checks/sample-edition.py red-letter-check-...
The project's reader and publisher must be running. No model or external source is called.
"""

import copy
import datetime as dt
import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.request

SECTIONS = ("world", "india", "politics", "business", "tech", "sports", "culture")

# Each story is deliberately fictional. The source URLs are illustrative placeholders.
STORIES = [
    {
        "id": "mumbai-rain", "section": "india",
        "headline": "Mumbai braces for heavy rain as the monsoon gathers strength",
        "summary": "Heavy rain is forecast across Mumbai as city teams prepare drainage crews, issue travel guidance and monitor rising water levels.",
        "source": "Fictional Mumbai weather bulletin",
        "image": ("monsoon.jpg", "Pedestrians carry red umbrellas as waves break over the seawall", "People shelter under umbrellas along the Mumbai waterfront."),
        "body": [
            "Mumbai’s weather bulletin forecasts a spell of heavy rain across the city, with the strongest showers expected during the evening commute. Municipal teams have placed drainage crews near low-lying roads and asked residents to check local travel updates before setting out.",
            "The city’s response desk said it would monitor water levels at vulnerable underpasses throughout the day. In the bulletin, officials urged commuters to allow extra time and avoid walking or driving through flooded streets.",
            "The forecast covers a broad area, and conditions can vary sharply between neighborhoods. The response desk said it would revise its guidance if the rain persisted longer than expected or if transport operators reported disruptions.",
            "For now, the city has kept its usual travel arrangements in place. Residents are being encouraged to follow the next bulletin for changes to the timing and intensity of the rain.",
        ],
    },
    {
        "id": "parliament-vote", "section": "politics",
        "headline": "Parliament backs a new schedule for publishing committee records",
        "summary": "A transparency vote sets a timetable for releasing committee documents and creates a public register of delayed records.",
        "source": "Fictional parliamentary proceedings",
        "image": ("parliament.jpg", "India’s flag above the circular Parliament building", "The old Parliament building in New Delhi."),
        "body": [
            "Parliament has approved a proposal to publish committee records on a fixed schedule. The measure gives committees a common timetable for releasing meeting papers and requires a public explanation when a document is delayed.",
            "Supporters said the register would make it easier to follow how proposals move through committee. Members who raised concerns asked how the new timetable would accommodate documents containing personal information.",
            "The approved text leaves existing privacy rules in place. Committee clerks will prepare guidance on redactions before the first register is published.",
            "The next step is to agree on a standard format for the register. The proposal’s timetable begins after that guidance is issued, allowing committees time to adapt their procedures.",
        ],
    },
    {
        "id": "container-freight", "section": "business",
        "headline": "Container freight rates ease as ports clear a summer backlog",
        "summary": "A freight survey shows lower spot rates on several routes as port operators report shorter queues.",
        "source": "Fictional freight market survey",
        "image": ("port.jpg", "Container cranes and stacked cargo at a port", "Illustration of cranes and container stacks at a cargo port."),
        "body": [
            "Container freight rates have eased on several major routes as port operators work through a summer backlog, according to an industry survey. The survey describes a gradual improvement in vessel turnaround times.",
            "The survey’s spot-rate measure tracks newly booked cargo space. Long-term contracts can move on a different schedule, so the latest figures give an early indication of market conditions.",
            "Port operators told the survey that extra shifts and revised berth schedules helped reduce queues. The report also noted that conditions remain uneven across routes and that some terminals still face congestion.",
            "The next survey will help show whether the improvement continues as seasonal demand changes. Shippers are watching both vessel delays and the availability of inland transport.",
        ],
    },
    {
        "id": "clay-tennis", "section": "sports",
        "headline": "Clay-court final turns on a late break in the deciding set",
        "summary": "A decisive service break settles the clay-court final after the finalists trade the opening two sets.",
        "source": "Fictional clay tournament match report",
        "image": ("tennis.jpg", "A player returns a backhand on a clay court", "Illustration of a red clay tennis court during a match."),
        "body": [
            "Mara Vale won the clay-court final with a late service break after splitting the opening two sets with Anika Sen. Both players held serve through much of the deciding set before Vale found an opening on return.",
            "The match report describes a contest shaped by long rallies and careful movement behind the baseline. The finalists traded points at the net when shorter balls offered a chance to finish the exchange.",
            "The decisive game featured two extended rallies before the returner converted the second break opportunity. A steady service game then closed out the match.",
            "The tournament’s next event moves to a faster surface. Players will have a short interval to adjust their return positions and prepare for a different style of play.",
        ],
    },
    {
        "id": "river-cities", "section": "world",
        "headline": "River cities agree to share flood forecasts across borders",
        "summary": "A regional agreement will give neighboring cities access to shared river readings and flood forecasts.",
        "source": "Fictional river cities forum statement",
        "body": [
            "A group of river cities has agreed to share water-level readings and short-term flood forecasts across municipal borders. The fictional forum’s statement says the arrangement will begin with a common dashboard for participating teams.",
            "Officials said the shared view could help downstream communities prepare when water rises upstream. Each city will continue to issue its own public warnings under existing procedures.",
            "The first phase focuses on readings from stations already operating along the river. Technical teams will review differences in measurement schedules before adding more sites.",
            "The forum plans to assess the exchange after the next rainy season. Its review will look at the timeliness of readings and whether local teams could use them during preparations.",
        ],
    },
    {
        "id": "repairable-sensors", "section": "tech",
        "headline": "Libraries test repairable sensors for tracking indoor heat",
        "summary": "A library network is trialing low-cost heat sensors designed for easy repair and local maintenance.",
        "source": "Fictional library technology trial report",
        "body": [
            "A library network is testing small indoor heat sensors that staff can open and repair. The trial will compare readings across reading rooms, entrances and other spaces with different ventilation patterns.",
            "The project uses replaceable components so a faulty part can be changed without discarding the entire device. Staff will record maintenance time alongside temperature readings.",
            "The sensors are intended to inform building decisions. The trial report says they will not collect names or identify visitors.",
            "At the end of the trial, the network will review whether the readings helped staff identify rooms that need shade or ventilation improvements.",
        ],
    },
    {
        "id": "theatre-tour", "section": "culture",
        "headline": "A traveling theatre company brings a restored play to smaller towns",
        "summary": "A touring company is taking a newly restored stage text to community theatres with a compact, adaptable production.",
        "source": "Fictional theatre tour programme",
        "body": [
            "A touring theatre company is bringing a restored stage text to a series of smaller towns. Its programme describes a production designed to fit community stages with limited space and equipment.",
            "The company’s editors compared surviving versions of the play before settling on the text used in rehearsal. Their programme identifies passages where the versions differ.",
            "A small ensemble performs the work with a portable set that can be assembled in a day. Local venues will host discussions after selected performances.",
            "The tour’s organizers say the discussions will give audiences a chance to explore how the play changes when it is performed in different spaces.",
        ],
    },
    {
        "id": "night-rail", "section": "world",
        "headline": "Cross-border rail partners outline an overnight service trial",
        "summary": "Rail operators have outlined a fictional overnight trial that would connect two cities across a border.",
        "source": "Fictional rail partnership notice",
        "body": [
            "Two rail operators have outlined plans for a limited overnight service linking cities on either side of a border. The notice describes a trial timetable with an early-morning arrival at each end.",
            "The operators will use the trial to examine station handovers and passenger information. Tickets would go on sale only after the operating timetable is confirmed.",
            "The proposal includes a shared information page explaining changes at the border station. Existing daytime services would continue on their current schedules.",
            "The partners expect to review the trial after its first operating period, using passenger feedback and departure records to assess the next step.",
        ],
    },
    {
        "id": "coastal-schools", "section": "india",
        "headline": "Coastal schools prepare shared plans for the rainy season",
        "summary": "A group of coastal schools is coordinating travel notices and classroom plans for days of intense rain.",
        "source": "Fictional coastal schools circular",
        "body": [
            "A group of coastal schools is coordinating travel notices and classroom plans for the rainy season. The circular asks each school to keep families informed about changes to the normal timetable.",
            "The schools will use a shared notice format that identifies the affected routes and the time of the next update. Individual head teachers will make decisions for their own campuses.",
            "The circular also describes how teachers can share reading materials when travel is disrupted. It encourages families to contact the school if a notice does not reach them.",
            "A correction to the circular clarifies that the shared notice format applies to all participating schools. The earlier version named only the schools nearest the coast.",
        ],
        "correction": "Clarified that the shared notice format applies to all participating schools.",
    },
]


def timestamp(value):
    return value.astimezone(dt.timezone.utc).isoformat(timespec="seconds").replace("+00:00", "Z")


def source(story):
    key = story["id"]
    return {
        "id": f"sample-source-{key}",
        "publisher": story["source"],
        "url": f"https://example.org/red-letter-sample/{key}",
        "title": story["source"],
    }


def image(spec, origin):
    filename, alt, caption = spec
    return {
        "url": f"{origin}/media/{filename}",
        "alt": alt,
        "caption": caption,
        "credit": "Red Letter · AI illustration",
    }


def story_id(story):
    return f"sample-{story['id']}"


def payloads(reader_origin, now):
    now = now.astimezone(dt.timezone.utc)
    cutoff = now.replace(hour=12 if now.hour >= 12 else 0, minute=0, second=0, microsecond=0)
    articles = []
    for index, story in enumerate(STORIES):
        published = cutoff - dt.timedelta(minutes=90 + index * 7)
        updated = published + dt.timedelta(minutes=20) if story.get("correction") else published
        article = {
            "id": story_id(story), "revision": 2 if story.get("correction") else 1, "headline": story["headline"],
            "summary": story["summary"], "kind": "news",
            "publishedAt": timestamp(published), "updatedAt": timestamp(updated),
            "bodyMarkdown": "\n\n".join(story["body"]),
            "sectionSlugs": [story["section"]],
            "publicationByline": "Red Letter AI newsroom · Fictional sample",
            "sources": [source(story)], "corrections": [],
        }
        if story.get("correction"):
            article["corrections"] = [{
                "id": "sample-correction-schools", "publishedAt": timestamp(updated),
                "note": story["correction"],
            }]
        if "image" in story:
            article["image"] = image(story["image"], reader_origin)
        if story["id"] == "mumbai-rain":
            article["inlineMedia"] = [{
                "afterParagraph": 2,
                "image": image(STORIES[2]["image"], reader_origin),
            }]
        articles.append(article)

    by_section = {section: [] for section in SECTIONS}
    for story in STORIES:
        by_section[story["section"]].append(story_id(story))
    groups = {
        section: [{"id": f"sample-{section}", "articleIds": ids}]
        for section, ids in by_section.items()
    }
    groups["frontpage"] = [
        {"id": "sample-lead", "articleIds": [story_id(s) for s in STORIES[:4]]},
        {"id": "sample-more", "heading": "More stories",
         "articleIds": [story_id(s) for s in STORIES[4:]]},
    ]
    edition = {"id": f"sample-edition-{cutoff:%Y%m%d-%H}",
               "scheduledAt": timestamp(cutoff), "groupsBySection": groups}

    mumbai = STORIES[0]
    live_id = "sample-live-mumbai"
    live = {
        "id": live_id, "revision": 1,
        "headline": "Mumbai monsoon rain: city preparations and travel updates",
        "summary": "Follow the fictional city response as heavy rain moves across Mumbai.",
        "status": "active",
        "publishedAt": timestamp(cutoff - dt.timedelta(minutes=65)),
        "updatedAt": timestamp(cutoff - dt.timedelta(minutes=10)),
        "updates": [
            {"id": "sample-rain-forecast", "publishedAt": timestamp(cutoff - dt.timedelta(minutes=65)),
             "text": "The weather bulletin forecasts heavy rain during the evening commute.",
             "sources": [source(mumbai)]},
            {"id": "sample-rain-crews", "publishedAt": timestamp(cutoff - dt.timedelta(minutes=10)),
             "text": "The city response desk says drainage crews are positioned near vulnerable underpasses.",
             "sources": [source(mumbai)]},
        ],
        "relatedArticleIds": [story_id(mumbai)],
    }
    briefing = {
        "id": "sample-catch-up", "revision": 1, "updatedAt": timestamp(now),
        "items": [
            {"id": "sample-brief-rain", "headline": "Mumbai rain preparations",
             "summary": "Follow the latest fictional weather and travel updates.",
             "target": {"kind": "live", "id": live_id}},
            {"id": "sample-brief-vote", "headline": "A timetable for committee records",
             "summary": "Parliament approves a register for delayed documents.",
             "target": {"kind": "article", "id": story_id(STORIES[1])}},
            {"id": "sample-brief-freight", "headline": "Freight rates ease",
             "summary": "A survey describes shorter port queues on several routes.",
             "target": {"kind": "article", "id": story_id(STORIES[2])}},
            {"id": "sample-brief-sensors", "headline": "Libraries trial heat sensors",
             "summary": "The devices use replaceable parts for local maintenance.",
             "target": {"kind": "article", "id": story_id(STORIES[5])}},
        ],
    }
    return articles, edition, live, briefing


def compose(project, *args):
    try:
        result = subprocess.run(
            ["docker", "compose", "-p", project, *args],
            check=True, capture_output=True, text=True, timeout=30,
        )
    except (OSError, subprocess.SubprocessError):
        raise SystemExit("Could not inspect the disposable Compose project.") from None
    return result.stdout.strip()


def port_setting(name):
    value = os.environ.get(name, "")
    if not value.isascii() or not value.isdigit() or not 1 <= int(value) <= 65535:
        raise SystemExit(f"Export a valid {name} first.")
    return int(value)


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


# Never send publisher credentials through a proxy or follow a redirect.
LOCAL_HTTP = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())


def request(origin, path, token=None, payload=None):
    headers = {"Accept": "application/json"}
    data = None
    if payload is not None:
        data = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        headers["Content-Type"] = "application/json"
    if token:
        headers["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(origin + path, data=data, headers=headers,
                                 method="PUT" if data is not None else "GET")
    try:
        with LOCAL_HTTP.open(req, timeout=15) as response:
            return response.status
    except urllib.error.HTTPError as error:
        return error.code
    except (OSError, urllib.error.URLError):
        raise SystemExit("The local reader or publisher could not be reached.") from None


def main():
    if len(sys.argv) != 2 or not re.fullmatch(r"red-letter-check-[a-z0-9][a-z0-9-]*", sys.argv[1]):
        raise SystemExit("Usage: sample-edition.py red-letter-check-<disposable-project>")
    project = sys.argv[1]
    reader_port = port_setting("READER_PORT")
    publisher_port = port_setting("PUBLISHER_PORT")
    if reader_port == publisher_port:
        raise SystemExit("Reader and publisher ports must be different.")
    running = set(compose(project, "ps", "--status", "running", "--services").splitlines())
    if not {"reader", "publisher", "db"}.issubset(running) or running - {"reader", "publisher", "db"}:
        raise SystemExit("Run only db, reader and publisher in this disposable project.")
    for service, internal, external in (("reader", "8080", reader_port), ("publisher", "8081", publisher_port)):
        if compose(project, "port", service, internal) != f"127.0.0.1:{external}":
            raise SystemExit(f"The {service} port does not match this project’s loopback binding.")
    reader = f"http://127.0.0.1:{reader_port}"
    publisher = f"http://127.0.0.1:{publisher_port}"
    if request(reader, "/ready") != 200 or request(publisher, "/ready") != 200:
        raise SystemExit("The disposable reader and publisher must both be ready.")
    if request(reader, "/v1/editions/current") != 503:
        raise SystemExit("Refusing to replace an existing or unavailable published issue.")
    if request(reader, "/v1/catch-up") != 204:
        raise SystemExit("Refusing to replace an existing or unavailable catch-up briefing.")
    articles, edition, live, briefing = payloads(reader, dt.datetime.now(dt.timezone.utc))
    for path in [f"/v1/articles/{a['id']}" for a in articles] + [f"/v1/live/{live['id']}"]:
        if request(reader, path) != 404:
            raise SystemExit("A sample identifier already exists. Use an empty disposable project.")
    token = compose(project, "exec", "-T", "publisher", "sh", "-c", 'printf %s "$PUBLISHER_TOKEN"')
    if not token or not re.fullmatch(r"[A-Za-z0-9_-]+", token):
        raise SystemExit("The disposable publisher token is unavailable.")
    operations = []
    for article in articles:
        path = f"/v1/publish/articles/{article['id']}"
        if article["revision"] == 2:
            original = copy.deepcopy(article)
            original["revision"] = 1
            original["updatedAt"] = original["publishedAt"]
            original["corrections"] = []
            original["bodyMarkdown"] = original["bodyMarkdown"].replace(
                "A correction to the circular clarifies that the shared notice format applies to all participating schools. The earlier version named only the schools nearest the coast.",
                "The circular says the shared notice format applies to schools nearest the coast.",
            )
            operations.append((path, original))
        operations.append((path, article))
    operations += [(f"/v1/publish/editions/{edition['id']}", edition),
                   (f"/v1/publish/live/{live['id']}", live),
                   ("/v1/publish/catch-up", briefing)]
    for path, payload in operations:
        status = request(publisher, path, token, payload)
        if status != 200:
            raise SystemExit(f"Sample publication stopped at {path} with HTTP {status}.")
    print(f"Published fictional sample edition {edition['id']} to {project}.")


if __name__ == "__main__":
    main()
