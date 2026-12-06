from datetime import datetime, timezone
from typing import Annotated, Literal

from pydantic import AfterValidator, AwareDatetime, BaseModel, ConfigDict, Field, HttpUrl, StringConstraints, model_validator

UtcDateTime = Annotated[AwareDatetime, AfterValidator(lambda value: value.astimezone(timezone.utc))]

Id = Annotated[str, StringConstraints(pattern=r"^[A-Za-z0-9][A-Za-z0-9_-]{0,127}$")]
Text = Annotated[str, StringConstraints(strip_whitespace=True, min_length=1, max_length=2000)]
Section = Literal["world", "india", "politics", "business", "tech", "sports", "culture"]
SectionKey = Literal["frontpage", "world", "india", "politics", "business", "tech", "sports", "culture"]
SECTIONS = ("frontpage", "world", "india", "politics", "business", "tech", "sports", "culture")


class Model(BaseModel):
    model_config = ConfigDict(extra="forbid")


class Source(Model):
    id: Id
    publisher: Text
    url: HttpUrl
    title: Text | None = None
    publishedAt: UtcDateTime | None = None


class Image(Model):
    url: HttpUrl
    alt: Annotated[str, Field(max_length=500)]
    caption: Text | None = None
    credit: Text | None = None


class Version(Model):
    id: Id
    revision: Annotated[int, Field(strict=True, ge=1, le=2_147_483_647)]


class Correction(Model):
    id: Id
    publishedAt: UtcDateTime
    note: Text


class ArticleCard(Model):
    id: Id
    headline: Text
    kind: Literal["news", "opinion"]
    publishedAt: UtcDateTime
    summary: Text | None = None
    image: Image | None = None


class Article(ArticleCard, Version):
    updatedAt: UtcDateTime
    bodyMarkdown: Annotated[str, StringConstraints(strip_whitespace=True, min_length=1, max_length=100_000)]
    sectionSlugs: Annotated[list[Section], Field(min_length=1, max_length=7)]
    publicationByline: Text
    sources: Annotated[list[Source], Field(min_length=1, max_length=50)]
    corrections: Annotated[list[Correction], Field(max_length=100)] = Field(default_factory=list)

    @model_validator(mode="after")
    def check_times_and_sections(self):
        if self.updatedAt < self.publishedAt or len(set(self.sectionSlugs)) != len(self.sectionSlugs):
            raise ValueError("Invalid update time or duplicate section")
        if any(not self.publishedAt <= item.publishedAt <= self.updatedAt for item in self.corrections):
            raise ValueError("Correction must be within the article's publication history")
        if len(set(item.id for item in self.corrections)) != len(self.corrections):
            raise ValueError("Correction IDs must be unique")
        return self


class ArticleDetail(Article):
    relatedLiveId: Id | None = None


class Alias(Model):
    articleId: Id


class Withdrawal(Model):
    revision: Annotated[int, Field(strict=True, ge=2, le=2_147_483_647)]
    notice: Text


class WithdrawalNotice(Model):
    headline: Text
    withdrawnAt: UtcDateTime
    notice: Text


class Group(Model):
    id: Id
    heading: Text | None = None
    articleIds: Annotated[list[Id], Field(min_length=1, max_length=30)]


class PublicGroup(Model):
    id: Id
    heading: Text | None = None
    articles: list[ArticleCard]


class EditionInput(Model):
    id: Id
    scheduledAt: UtcDateTime
    groupsBySection: dict[SectionKey, Annotated[list[Group], Field(min_length=1, max_length=12)]]

    @model_validator(mode="after")
    def check_groups(self):
        if set(self.groupsBySection) != set(SECTIONS):
            raise ValueError("A complete edition requires the front page and every section")
        for groups in self.groupsBySection.values():
            ids = [article for group in groups for article in group.articleIds]
            if len(set(ids)) != len(ids) or len(set(group.id for group in groups)) != len(groups):
                raise ValueError("A section cannot repeat articles or group IDs")
        return self


class Edition(Model):
    id: Id
    scheduledAt: UtcDateTime
    publishedAt: UtcDateTime
    isDelayed: bool
    groupsBySection: dict[SectionKey, list[PublicGroup]]


class EditionSection(Model):
    id: Id
    scheduledAt: UtcDateTime
    publishedAt: UtcDateTime
    isDelayed: bool
    section: Section
    groups: list[PublicGroup]


class LiveUpdate(Model):
    id: Id
    publishedAt: UtcDateTime
    text: Text
    sources: Annotated[list[Source], Field(min_length=1, max_length=30)]


class LiveInput(Version):
    headline: Text
    summary: Text
    status: Literal["active", "ended"]
    publishedAt: UtcDateTime
    updatedAt: UtcDateTime
    updates: Annotated[list[LiveUpdate], Field(min_length=1, max_length=300)]
    relatedArticleIds: Annotated[list[Id], Field(max_length=30)] = Field(default_factory=list)

    @model_validator(mode="after")
    def check_history(self):
        if len(set(item.id for item in self.updates)) != len(self.updates):
            raise ValueError("Live-update IDs must be unique")
        if any(item.publishedAt < self.publishedAt for item in self.updates):
            raise ValueError("Live updates cannot predate the event")
        if max(item.publishedAt for item in self.updates) != self.updatedAt:
            raise ValueError("updatedAt must equal the latest substantive update")
        if len(set(self.relatedArticleIds)) != len(self.relatedArticleIds):
            raise ValueError("Related article IDs must be unique")
        return self


class LiveEvent(Version):
    headline: Text
    summary: Text
    status: Literal["active", "ended"]
    publishedAt: UtcDateTime
    updatedAt: UtcDateTime
    updates: list[LiveUpdate]
    relatedArticles: list[ArticleCard]


class Target(Model):
    kind: Literal["article", "live"]
    id: Id


class BriefingItem(Model):
    id: Id
    headline: Text
    summary: Text
    target: Target | None = None


class BriefingInput(Version):
    updatedAt: UtcDateTime
    items: Annotated[list[BriefingItem], Field(max_length=5)]

    @model_validator(mode="after")
    def check_items(self):
        if len(set(item.id for item in self.items)) != len(self.items):
            raise ValueError("Briefing item IDs must be unique")
        return self


class Briefing(Model):
    id: Id
    updatedAt: UtcDateTime
    items: list[BriefingItem]


class Receipt(Model):
    id: Id
    revision: int | None = None
    replayed: bool


class Error(Model):
    code: str
    message: str
    withdrawal: WithdrawalNotice | None = None
