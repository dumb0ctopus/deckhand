/** Emojis, in the order phones show them: each with its name, and after a semicolon the other words that bring
    it up while typing. A word may only be there once. */
const ALL = {
  smileys: `
😀 grinning face; happy|😃 big smile; yay|😄 smiling eyes; glad|😁 beaming face; grin|😆 laughing face; haha
😅 nervous laugh; phew sweat|🤣 rolling with laughter; rofl hilarious|😂 tears of joy; lol lmao laughing funny
🙂 slight smile; okay|🙃 upside-down face; sarcasm|🫠 melting face; melting|😉 wink; winking
😊 blushing smile; blush pleased|😇 halo; angel innocent|🥰 in love; adore loving|😍 heart eyes; gorgeous stunning
🤩 star-struck; amazing wow|😘 blowing a kiss; kiss mwah|😗 kissing face|☺️ warm smile|😚 kiss with closed eyes
😙 kiss with smiling eyes|🥲 smile with a tear; bittersweet|😋 yum; yummy tasty delicious|😛 tongue out
😜 cheeky wink; cheeky|🤪 zany face; crazy silly|😝 tongue out, eyes shut|🤑 money mouth; rich|🤗 hug; hugs hugging
🤭 oops; giggle|🫢 shocked, hand on mouth; gasp|🫣 peeking; peek|🤫 shush; quiet secret shh
🤔 thinking; hmm wonder think|🫡 salute|🤐 zipped mouth|🤨 raised eyebrow; suspicious|😐 straight face; neutral meh
😑 no expression|😶 no mouth; speechless|🫥 fading face|😶‍🌫️ face in the clouds|😏 smirk|😒 unamused; annoyed
🙄 eye roll; whatever|😬 grimace; awkward yikes|😮‍💨 sigh; relief exhausted|🤥 long nose; liar lie|🫨 shaking face
😌 relieved; calm|😔 pensive; disappointed|😪 sleepy|🤤 drooling|😴 asleep; sleep sleeping tired zzz
🫩 bags under the eyes|😷 face mask; sick|🤒 thermometer; ill fever|🤕 hurt head; injured|🤢 queasy; gross nauseous
🤮 throwing up; vomit disgusting|🤧 sneezing; flu sneeze|🥵 too hot; sweating|🥶 freezing; cold
🥴 woozy; drunk tipsy|😵 knocked out; dizzy|😵‍💫 spiral eyes|🤯 mind blown; mindblowing|🤠 cowboy
🥳 party face; celebrate|🥸 disguise|😎 sunglasses; cool|🤓 nerd; geek|🧐 monocle|😕 confused|🫤 unsure mouth
😟 worried; worry|🙁 slight frown|☹️ frown|😮 surprised; surprise|😯 hushed|😲 astonished; omg
😳 flushed; embarrassed|🥺 pleading; please|🥹 holding back tears; touched|😦 frown with open mouth|😧 anguished
😨 fearful; scared afraid|😰 anxious; anxiety stressed|😥 sad but relieved|😢 crying; sad cry|😭 sobbing; sob
😱 screaming; scream|😖 confounded|😣 struggling|😞 let down|😓 cold sweat|😩 weary; ugh|😫 worn out
🥱 yawning; bored yawn boring|😤 huffing; triumph|😡 furious; rage|😠 angry; mad anger|🤬 swearing
😈 smiling devil; devil evil|👿 angry devil|💀 skull; dead|☠️ skull and crossbones|💩 poo; poop|🤡 clown|👹 ogre
👺 goblin|👻 ghost; boo halloween|👽 alien|👾 space invader|🤖 robot|😺 smiling cat|😸 grinning cat
😹 cat with tears of joy|😻 cat with heart eyes|😼 smirking cat|😽 kissing cat|🙀 shocked cat|😿 crying cat
😾 grumpy cat|🙈 see no evil|🙉 hear no evil`,
  people: `
👋 wave; hello hi hey bye goodbye|🤚 back of a hand|🖐️ open hand|✋ raised hand; stop|🖖 live long and prosper
🫱 hand to the right|🫲 hand to the left|🫷 pushing left|🫸 pushing right|👌 perfect; ok|🤌 pinched fingers
🤏 tiny pinch|✌️ peace|🤞 fingers crossed; hopefully|🫰 finger heart|🤟 love you, in signs|🤘 rock on|🤙 call me
👈 pointing left|👉 pointing right|👆 pointing up|🖕 middle finger|👇 pointing down|☝️ one finger up
🫵 pointing at you|👍 thumbs up; yes good agreed|👎 thumbs down; no bad dislike|✊ raised fist|👊 fist bump
🤛 fist to the left|🤜 fist to the right|👏 clapping; clap bravo applause congrats|🙌 hands up; hooray praise
🫶 heart hands|👐 open hands|🤲 palms together, open|🫳 palm down|🫴 palm up|🤝 handshake; deal
🙏 folded hands; thanks pray grateful amen|✍️ writing hand|💅 nail polish; nails|🤳 selfie
💪 muscle; strong gym strength|🦾 mechanical arm|🦿 mechanical leg|🦵 leg|🦶 foot|👂 ear|🦻 hearing aid|👃 nose
🧠 brain|🫀 real heart|🫁 lungs|🦷 tooth|🦴 bone|👀 eyes; looking look|👁️ eye|👅 tongue|👄 mouth|🫦 biting a lip
👶 baby|🧒 child; kid|👦 boy|👧 girl|🧑 person|👱 fair-haired person|👨 man|🧔 beard|👩 woman|🧓 older person
👴 grandpa; grandfather|👵 grandma; grandmother|🙍 frowning person|🙎 pouting person|🙅 no way|🙆 all fine
💁 tipping a hand|🙋 raising a hand|🧏 deaf person|🙇 bowing|🤦 facepalm|🤷 shrug; idk dunno|🤦‍♂️ man, facepalm
🤦‍♀️ woman, facepalm|🤷‍♂️ man shrugging|🤷‍♀️ woman shrugging|🧑‍⚕️ health worker; doctor nurse
🧑‍🎓 student; graduate|🧑‍🏫 teacher|🧑‍⚖️ judge|🧑‍🌾 farmer|🧑‍🍳 cook; chef|🧑‍🔧 mechanic|🧑‍🏭 factory worker
🧑‍💼 office worker|🧑‍🔬 scientist|🧑‍💻 at the computer; coding developer programmer|🧑‍🎤 singer|🧑‍🎨 artist
🧑‍✈️ pilot|🧑‍🚀 astronaut|🧑‍🚒 firefighter|👮 police officer; police|🕵️ detective|💂 guard|🥷 ninja|👷 builder
🤴 prince|👸 princess|👳 turban|🧕 headscarf; hijab|🤵 tuxedo|👰 veil; bride|🤰 pregnant|🤱 breastfeeding
👼 baby angel|🎅 father christmas; santa|🤶 mother christmas|🦸 superhero|🦹 supervillain|🧙 mage; wizard|🧚 fairy
🧛 vampire|🧜 merperson; mermaid|🧝 elf|🧞 genie|🧟 zombie|🧌 troll|💆 face massage; massage|💇 haircut
🚶 walking; walk|🧍 standing|🧎 kneeling|🏃 running; run|💃 dancing woman; dance dancing|🕺 dancing man
🕴️ levitating suit|👯 bunny ears|🧖 steam room; sauna|🧗 climbing|🏇 horse racing|⛷️ skier; skiing
🏂 snowboarder; snowboarding|🏌️ golfer|🏄 surfer; surfing|🚣 rowing|🏊 swimmer; swimming|⛹️ bouncing a ball
🏋️ lifting weights; workout|🚴 cyclist; cycling|🚵 mountain biker|🤸 cartwheel|🤼 wrestling|🤺 fencing
🤽 water polo|🤾 handball|🤹 juggling|🧘 meditation; yoga|🛀 bath|🛌 in bed|👫 woman and man|👬 two men|👭 two women
💏 couple kissing|💑 couple with a heart; couple|👪 family|🗣️ speaking head|👤 one silhouette
👥 two silhouettes; team|🫂 people hugging`,
  nature: `
🐵 monkey face|🐒 monkey|🦍 gorilla|🦧 orangutan|🐶 dog face; puppy|🐕 dog|🦮 guide dog|🐩 poodle|🐺 wolf|🦊 fox
🦝 raccoon|🐱 cat face; kitten kitty|🐈 cat|🐈‍⬛ black cat|🦁 lion|🐯 tiger face|🐅 tiger|🐆 leopard|🐴 horse face
🫎 moose|🫏 donkey|🐎 horse|🦄 unicorn|🦓 zebra|🦌 deer|🦬 bison|🐮 cow face|🐂 ox|🐃 water buffalo|🐄 cow
🐷 pig face|🐖 pig|🐗 boar|🐽 pig nose|🐏 ram|🐑 sheep|🐐 goat|🐪 camel|🐫 camel with two humps|🦙 llama|🦒 giraffe
🐘 elephant|🦣 mammoth|🦏 rhino|🦛 hippo|🐭 mouse face|🐁 mouse|🐀 rat|🐹 hamster|🐰 bunny face; bunny|🐇 rabbit
🐿️ chipmunk; squirrel|🦫 beaver|🦔 hedgehog|🦇 bat|🐻 bear|🐻‍❄️ polar bear|🐨 koala|🐼 panda|🦥 sloth|🦦 otter
🦨 skunk|🦘 kangaroo|🦡 badger|🐾 paw prints; paws|🦃 turkey|🐔 chicken|🐓 rooster|🐣 hatching chick|🐤 baby chick
🐥 chick from the front|🐦 bird|🐧 penguin|🕊️ dove|🦅 eagle|🦆 duck|🦢 swan|🦉 owl|🦤 dodo|🪶 feather
🪽 wing; wings|🦩 flamingo|🦚 peacock|🦜 parrot|🐦‍⬛ black bird|🪿 goose|🐦‍🔥 phoenix|🐸 frog|🐊 crocodile
🐢 turtle; tortoise|🦎 lizard|🐍 snake|🐲 dragon face|🐉 dragon|🦕 long-necked dinosaur; dinosaur|🦖 t-rex
🐳 spouting whale|🐋 whale|🐬 dolphin|🦭 seal|🐟 fish|🐠 tropical fish|🐡 blowfish|🦈 shark|🐙 octopus|🐚 shell
🪸 coral|🪼 jellyfish|🐌 snail|🦋 butterfly|🐛 bug; caterpillar|🐜 ant|🐝 bee; honeybee|🪲 beetle
🐞 ladybird; ladybug|🦗 cricket|🪳 cockroach|🕷️ spider|🕸️ spider web|🦂 scorpion|🦟 mosquito|🪰 fly|🪱 worm
🦠 microbe; virus germ|💐 bouquet; flowers|🌸 cherry blossom; blossom|💮 white flower|🪷 lotus|🏵️ rosette|🌹 rose
🥀 wilted flower|🌺 hibiscus|🌻 sunflower|🌼 yellow flower; flower|🌷 tulip|🪻 hyacinth|🌱 seedling; sprout
🪴 potted plant; plant|🌲 evergreen|🌳 tree|🌴 palm tree|🌵 cactus|🌾 sheaf of rice|🌿 herb|☘️ shamrock
🍀 four-leaf clover; luck lucky|🍁 maple leaf; autumn|🍂 fallen leaves|🍃 leaves in the wind|🪹 empty nest
🪺 nest with eggs|🍄 mushroom|🪨 rock|🪵 wood|🌑 new moon|🌒 waxing crescent|🌓 first quarter|🌔 waxing moon
🌕 full moon|🌖 waning moon|🌗 last quarter|🌘 waning crescent|🌙 crescent moon; moon night goodnight
🌚 new moon face|🌛 first quarter face|🌜 last quarter face|🌝 full moon face|☀️ sun; sunny|🌞 sun with a face
🪐 ringed planet; planet saturn|⭐ star|🌟 glowing star|🌠 shooting star|🌌 milky way; galaxy|☁️ cloud; cloudy
⛅ sun behind a cloud|⛈️ thunderstorm|🌤️ mostly sunny|🌥️ mostly cloudy|🌦️ sun and rain
🌧️ rain cloud; rain raining rainy|🌨️ snow cloud|🌩️ lightning cloud|🌪️ tornado|🌫️ fog; foggy|🌬️ wind; windy
🌀 cyclone; hurricane|🌈 rainbow|☂️ open umbrella|☔ umbrella in the rain; umbrella|🌂 closed umbrella
🌡️ thermometer; temperature|⛱️ beach umbrella|⚡ lightning; electric|❄️ snowflake; snow snowing winter
☃️ snowman in snow|⛄ snowman|☄️ comet|🔥 fire; lit hot|💧 droplet|🌊 wave of water; ocean sea
🌐 globe; internet online|🌍 earth, africa and europe; earth world|🌎 earth, the americas`,
  food: `
🍇 grapes|🍈 melon|🍉 watermelon|🍊 orange; tangerine|🍋 lemon|🍋‍🟩 lime|🍌 banana|🍍 pineapple|🥭 mango
🍎 red apple; apple|🍏 green apple|🍐 pear|🍑 peach|🍒 cherries; cherry|🍓 strawberry; strawberries
🫐 blueberries; blueberry|🥝 kiwi|🍅 tomato|🫒 olive|🥥 coconut|🥑 avocado|🍆 aubergine; eggplant|🥔 potato
🥕 carrot|🌽 corn|🌶️ chilli; spicy pepper|🫑 bell pepper|🥒 cucumber|🥬 leafy green; lettuce|🥦 broccoli|🧄 garlic
🧅 onion|🥜 peanuts|🫘 beans|🌰 chestnut|🫚 ginger|🫛 pea pod; peas|🍞 bread; toast|🥐 croissant|🥖 baguette
🫓 flatbread|🥨 pretzel|🥯 bagel|🥞 pancakes; pancake|🧇 waffle|🧀 cheese|🍖 meat on the bone|🍗 chicken leg
🥩 steak|🥓 bacon|🍔 burger; hamburger|🍟 fries; chips|🍕 pizza|🌭 hot dog; hotdog|🥪 sandwich|🌮 taco; tacos
🌯 burrito|🫔 tamale|🥙 stuffed flatbread; kebab|🧆 falafel|🥚 egg; eggs|🍳 fried egg; cooking breakfast
🥘 pan of food; paella|🍲 pot of food; stew|🫕 fondue|🥣 bowl with a spoon; cereal|🥗 salad|🍿 popcorn; movie
🧈 butter|🧂 salt|🥫 canned food|🍱 bento|🍘 rice cracker|🍙 rice ball|🍚 rice|🍛 curry|🍜 noodles; ramen
🍝 spaghetti; pasta|🍠 sweet potato|🍢 oden|🍣 sushi|🍤 fried prawn; prawn|🍥 fish cake|🥮 moon cake|🍡 dango
🥟 dumpling; dumplings|🥠 fortune cookie|🥡 takeaway; takeout|🦪 oyster|🦀 crab|🦞 lobster|🦐 shrimp|🦑 squid
🍦 soft ice cream|🍧 shaved ice|🍨 ice cream|🍩 doughnut; donut|🍪 cookie; cookies biscuit
🎂 birthday cake; birthday bday|🍰 cake; dessert|🧁 cupcake|🥧 pie|🍫 chocolate|🍬 sweets; candy|🍭 lollipop
🍮 custard|🍯 honey|🍼 baby bottle|🥛 milk|☕ coffee; tea|🫖 teapot|🍵 green tea|🍶 sake
🍾 popping champagne; champagne|🍷 wine|🍸 cocktail; martini|🍹 tropical drink|🍺 beer|🍻 beers; pub
🥂 clinking glasses; cheers|🥃 whisky; whiskey|🫗 pouring|🥤 soft drink; soda|🧋 bubble tea|🧃 juice box; juice
🧉 mate|🧊 ice|🥢 chopsticks|🍽️ plate and cutlery; dinner lunch|🍴 knife and fork; eat eating hungry|🥄 spoon
🔪 kitchen knife; knife|🫙 jar`,
  fun: `
🎃 pumpkin|🎄 christmas tree; christmas xmas|🎆 fireworks|🎇 sparkler|🧨 firecracker|✨ sparkles; magic shiny
🎈 balloon|🎉 party popper; party congratulations celebration|🎊 confetti|🎋 tanabata tree|🎍 pine decoration
🎎 dolls|🎏 carp streamers|🎐 wind chime|🎑 moon viewing|🧧 red envelope|🎀 ribbon; bow|🎁 present; gift
🎗️ reminder ribbon|🎟️ admission ticket|🎫 ticket; tickets|🎖️ military medal|🏆 trophy; winner champion|🏅 medal
🥇 gold medal; first|🥈 silver medal|🥉 bronze medal|⚽ football; soccer|⚾ baseball|🥎 softball|🏀 basketball
🏐 volleyball|🏈 american football|🏉 rugby|🎾 tennis|🥏 frisbee|🎳 bowling|🏏 cricket bat|🏑 field hockey
🏒 ice hockey; hockey|🥍 lacrosse|🏓 table tennis; pingpong|🏸 badminton|🥊 boxing|🥋 martial arts; karate judo
🥅 goal|⛳ golf|⛸️ ice skate; skating|🎣 fishing|🤿 diving|🎽 running shirt|🎿 skis; ski|🛷 sledge; sled|🥌 curling
🎯 bullseye; target exactly|🪀 yo-yo|🪁 kite|🔫 water pistol|🎱 pool ball|🔮 crystal ball|🧿 evil eye|🪬 hamsa
🪄 magic wand|🎮 game controller; game gaming games|🕹️ joystick|🎰 slot machine|🎲 dice|🧩 puzzle
🧸 teddy bear; teddy|🪅 piñata|🪩 disco ball; disco|🪆 nesting dolls|♠️ spades|♥️ hearts|♦️ diamonds|♣️ clubs
♟️ chess pawn; chess|🃏 joker|🀄 mahjong|🎴 flower cards|🎭 theatre masks; theatre drama|🖼️ framed picture; picture
🎨 palette; art painting|🧵 thread|🪡 needle|🧶 yarn; knitting|🪢 knot|🎼 sheet music|🎵 music note
🎶 music notes; music song songs|🎙️ studio microphone; podcast|🎤 microphone; karaoke|🎧 headphones|📻 radio
🎷 saxophone|🪗 accordion|🎸 guitar|🎹 piano|🎺 trumpet|🎻 violin|🪕 banjo|🥁 drum; drums|🪘 long drum|🪇 maracas
🪈 flute|🎬 clapper; film movies|🎪 circus|🎠 carousel|🎡 ferris wheel|🛝 playground slide; playground`,
  travel: `
🚗 car|🚕 taxi|🚙 suv|🛻 pickup truck|🚌 bus|🚎 trolleybus|🏎️ racing car; race|🚓 police car|🚑 ambulance
🚒 fire engine|🚐 minibus|🚚 delivery truck; delivery|🚛 lorry; truck|🚜 tractor|🏍️ motorbike; motorcycle
🦽 manual wheelchair|🦼 powered wheelchair|🛵 scooter|🛺 auto rickshaw|🚲 bicycle; bike|🛴 kick scooter
🛹 skateboard|🛼 roller skate|🚏 bus stop|🛣️ motorway|🛤️ railway track|🛢️ oil drum|⛽ fuel; petrol gas|🛞 wheel
🚨 police light; alert emergency|🚥 traffic lights; traffic|🚦 traffic light|🛑 stop sign|🚧 roadworks|⚓ anchor
🛟 lifebuoy|⛵ sailing boat; sailing|🛶 canoe|🚤 speedboat; boat|🛳️ cruise ship; cruise|⛴️ ferry|🛥️ motorboat
🚢 ship|✈️ plane; airplane flight flying|🛩️ small plane|🛫 taking off; departure|🛬 landing; arrival|🪂 parachute
💺 seat|🚁 helicopter|🚟 suspension railway|🚠 mountain cable car|🚡 cable car|🛰️ satellite|🚀 rocket; launch
🛸 flying saucer; ufo|🚂 steam train|🚃 railway carriage|🚄 high-speed train|🚅 bullet train|🚆 train
🚇 metro; subway underground|🚈 light rail|🚉 station|🚊 tram|🚝 monorail|🛎️ bellhop bell
🧳 luggage; suitcase packing|⌛ hourglass|⏳ hourglass running; waiting|⌚ watch|⏰ alarm clock; alarm|⏱️ stopwatch
⏲️ timer|🕰️ mantel clock|🕛 twelve o'clock; time|🗺️ world map; map|🧭 compass|🏔️ snowy mountain
⛰️ mountain; mountains|🌋 volcano|🗻 mount fuji|🏕️ camping|🏖️ beach; vacation holiday|🏜️ desert
🏝️ desert island; island|🏞️ national park|🏟️ stadium|🏛️ classical building; museum
🏗️ building works; construction|🧱 brick|🛖 hut|🏘️ houses|🏚️ derelict house|🏠 house; home|🏡 house with a garden
🏢 office building; office|🏣 post office|🏥 hospital|🏦 bank|🏨 hotel|🏪 corner shop|🏫 school|🏬 department store
🏭 factory|🏯 japanese castle|🏰 castle|💒 wedding|🗼 tower|🗽 statue of liberty|⛪ church|🕌 mosque|🛕 hindu temple
🕍 synagogue|⛩️ shrine|🕋 kaaba|⛲ fountain|⛺ tent|🌁 foggy city|🌃 night with stars|🏙️ cityscape; city
🌄 sunrise over mountains|🌅 sunrise; morning|🌆 city at dusk|🌇 sunset; evening|🌉 bridge at night; bridge
♨️ hot springs`,
  things: `
👓 glasses|🕶️ dark glasses|🥽 goggles|🥼 lab coat|🦺 safety vest|👔 shirt and tie|👕 t-shirt; shirt
👖 jeans; trousers|🧣 scarf|🧤 gloves|🧥 coat; jacket|🧦 socks|👗 dress|👘 kimono|🥻 sari|🩱 swimsuit|🩲 briefs
🩳 shorts|👙 bikini|👚 blouse|🪭 folding fan|👛 purse|👜 handbag|👝 clutch bag|🛍️ shopping bags; shopping
🎒 backpack|🩴 flip-flop|👞 smart shoe|👟 trainer; sneakers|🥾 hiking boot; hiking|🥿 flat shoe|👠 high heel; heels
👡 sandal|🩰 ballet shoes; ballet|👢 boot; boots|👑 crown; king queen|👒 sun hat|🎩 top hat
🎓 graduation cap; graduation graduated|🧢 cap|🪖 military helmet|⛑️ rescue helmet|💄 lipstick; makeup
💍 ring; engaged|💎 gem; diamond|🔇 muted|🔈 quiet speaker|🔉 speaker|🔊 loud speaker; loud
📢 loudspeaker; announcement|📣 megaphone|📯 post horn|🔔 bell|🔕 silent bell|📱 phone; mobile
📲 phone with an arrow|☎️ telephone|📞 receiver; call|📟 pager|📠 fax|🔋 battery|🪫 low battery|🔌 plug|💻 laptop
🖥️ desktop computer; computer|🖨️ printer|⌨️ keyboard|🖱️ computer mouse|💽 minidisc|💾 floppy disk; save|💿 cd
📀 dvd|🧮 abacus|🎥 film camera|📽️ projector|📺 tv; television|📷 camera|📸 camera with a flash; photo photos
📹 video camera; video|📼 videotape|🔍 magnifying glass; search|🔎 magnifying glass to the right|🕯️ candle
💡 light bulb; idea ideas|🔦 torch; flashlight|🏮 red lantern|🪔 oil lamp|📔 decorated notebook|📕 red book
📖 open book; reading|📗 green book|📘 blue book|📙 orange book|📚 books; study studying|📓 notebook|📒 ledger
📃 curled page|📜 scroll|📄 page|📰 newspaper; news|📑 bookmark tabs|🔖 bookmark|🏷️ label; tag|💰 money bag; money
🪙 coin|💴 yen|💵 dollars; cash|💶 euros|💷 pounds|💸 flying money|💲 dollar sign|💱 currency exchange
💳 credit card; payment|🧾 receipt|💹 rising chart|✉️ envelope; mail letter|📧 email|📨 incoming envelope
📩 envelope with an arrow|📤 outbox|📥 inbox|📦 parcel; package|📫 letterbox|📬 letterbox with post
📭 empty letterbox|📮 postbox|🗳️ ballot box; vote|✏️ pencil|✒️ black nib|🖋️ fountain pen|🖊️ pen|🖌️ paintbrush
🖍️ crayon|📝 memo; note notes|💼 briefcase; work job|📁 folder|📂 open folder|🗂️ dividers|📅 calendar; date
📆 tear-off calendar|🗒️ spiral notepad|🗓️ spiral calendar; schedule|📇 card index|📈 chart going up
📉 chart going down|📊 bar chart|📋 clipboard; list|📌 pushpin|📍 pin; location|📎 paperclip|🖇️ linked paperclips
📏 ruler|📐 set square|✂️ scissors|🗃️ card file box|🗄️ filing cabinet|🗑️ bin; trash rubbish|🔒 locked; lock
🔓 unlocked; unlock|🔏 locked with a pen|🔐 locked with a key|🔑 key; password|🗝️ old key|🔨 hammer|🪓 axe|⛏️ pick
⚒️ hammer and pick|🛠️ hammer and spanner; tools fix|🗡️ dagger|⚔️ crossed swords|💣 bomb|🪃 boomerang
🏹 bow and arrow|🛡️ shield|🪚 saw|🔧 spanner; wrench|🪛 screwdriver|🔩 nut and bolt|⚙️ gear; settings|🗜️ clamp
⚖️ balance scale; justice|🦯 white cane|🔗 link|⛓️ chains|🪝 hook|🧰 toolbox|🧲 magnet|🪜 ladder|⚗️ alembic
🧪 test tube; chemistry|🧫 petri dish|🧬 dna|🔬 microscope; science|🔭 telescope|📡 satellite dish
💉 syringe; vaccine|🩸 drop of blood; blood|💊 pill; medicine|🩹 plaster; bandage|🩼 crutch|🩺 stethoscope|🩻 x-ray
🚪 door|🛗 lift|🪞 mirror|🪟 window|🛏️ bed|🛋️ sofa; couch|🪑 chair|🚽 toilet|🪠 plunger|🚿 shower
🚰 tap water; tap|🛁 bathtub|🪤 mousetrap|🪒 razor|🧴 lotion bottle|🧷 safety pin|🧹 broom; cleaning
🧺 basket; laundry picnic|🧻 toilet roll|🪣 bucket|🧼 soap|🫧 bubbles|🪥 toothbrush|🧽 sponge|🧯 fire extinguisher
🛒 shopping trolley; groceries|🚬 cigarette; smoking|⚰️ coffin|🪦 headstone; rip|⚱️ funeral urn|🗿 moai|🪧 placard`,
  symbols: `
❤️ red heart; love|🩷 pink heart|🧡 orange heart|💛 yellow heart|💚 green heart|💙 blue heart|🩵 light blue heart
💜 purple heart|🖤 black heart|🩶 grey heart|🤍 white heart|🤎 brown heart|💔 broken heart; heartbroken
❤️‍🔥 heart on fire|❤️‍🩹 mending heart|❣️ heart exclamation|💕 two hearts|💞 circling hearts|💓 beating heart
💗 growing heart|💖 sparkling heart|💘 heart with an arrow; valentine|💝 heart with a ribbon|💟 heart decoration
💌 love letter|💋 kiss mark|💯 hundred points; hundred|💢 anger symbol|💥 bang; boom explosion|💫 dizzy star
💦 splashing sweat; splash|💨 dashing away; fast|🕳️ hole|💬 speech bubble; message chat
👁️‍🗨️ eye in a speech bubble|🗨️ speech bubble to the left|🗯️ angry bubble|💭 thought bubble; thought
💤 snoring; snore|✅ tick; done check correct|☑️ ticked box|✔️ tick mark|❌ cross; wrong|❎ cross in a box|➕ plus
➖ minus|➗ divide|✖️ multiply|🟰 equals|♾️ infinity; forever|‼️ double exclamation|⁉️ exclamation and question
❓ question|❔ white question|❕ white exclamation|❗ exclamation; important|〰️ wavy dash|⚠️ warning; careful caution
🚫 forbidden; banned|⛔ no entry|🚭 no smoking|🚷 no pedestrians|📵 no phones|🔞 over eighteen|☢️ radioactive
☣️ biohazard|⬆️ up arrow|↗️ up-right arrow|➡️ right arrow|↘️ down-right arrow|⬇️ down arrow|↙️ down-left arrow
⬅️ left arrow|↖️ up-left arrow|↕️ up and down|↔️ left and right|↩️ turning left|↪️ turning right|⤴️ turning up
⤵️ turning down|🔃 clockwise arrows|🔄 refresh arrows; refresh update|🔙 back arrow|🔚 end arrow|🔛 on arrow
🔜 soon arrow; soon|🔝 top arrow|♻️ recycling; recycle|🔀 shuffle|🔁 repeat; again|🔂 repeat once|▶️ play button
⏩ fast forward|⏭️ next track|⏯️ play or pause|◀️ reverse button|⏪ rewind|⏮️ previous track|⏸️ pause button
⏹️ stop button|⏺️ record button|⏏️ eject|🔅 dim|🔆 bright|📶 signal bars; signal|🛜 wireless; wifi|📳 vibration mode
📴 phone off|♿ wheelchair|🚹 men's room|🚺 women's room|🚻 restroom|🚼 baby symbol|🚾 water closet
🛂 passport control; passport|🛃 customs|🛄 baggage claim|🛅 left luggage|🆗 ok button|🆕 new button; new
🆒 cool button|🆓 free button; free|🆙 up button|🆘 sos; help|🆚 versus|🅰️ a, blood type|🅱️ b, blood type
🆎 ab, blood type|🅾️ o, blood type|🅿️ parking|ℹ️ information; info|🔢 numbers|🔤 letters|#️⃣ hash key|*️⃣ star key
0️⃣ zero key|1️⃣ one key|2️⃣ two key|3️⃣ three key|4️⃣ four key|5️⃣ five key|6️⃣ six key|7️⃣ seven key|8️⃣ eight key
9️⃣ nine key|🔟 ten key|🔴 red circle|🟠 orange circle|🟡 yellow circle|🟢 green circle|🔵 blue circle
🟣 purple circle|🟤 brown circle|⚫ black circle|⚪ white circle|🟥 red square|🟧 orange square|🟨 yellow square
🟩 green square|🟦 blue square|🟪 purple square|🟫 brown square|⬛ black square|⬜ white square|🔶 orange diamond
🔷 blue diamond|🔸 small orange diamond|🔹 small blue diamond|🔺 red triangle|🔻 red triangle down
💠 diamond with a dot|🔘 radio button|♈ aries|♉ taurus|♊ gemini|♋ cancer|♌ leo|♍ virgo|♎ libra|♏ scorpio
♐ sagittarius|♑ capricorn|♒ aquarius|♓ pisces|⛎ ophiuchus|♀️ female|♂️ male|⚧️ transgender|☮️ peace symbol
✝️ latin cross|☪️ star and crescent|🕉️ om|☸️ wheel of dharma|✡️ star of david|🔯 star with a dot|🕎 menorah
☯️ yin yang|☦️ orthodox cross|🛐 place of worship|⚛️ atom|🔱 trident|©️ copyright|®️ registered|™️ trademark
🏁 chequered flag; finish|🚩 red flag|🎌 crossed flags|🏴 black flag|🏳️ white flag; surrender
🏳️‍🌈 rainbow flag; pride|🏳️‍⚧️ transgender flag`,
};

/** The groups: { smileys: [{ e, name }, …], … }. */
export const GROUPS = {};
/** The emoji that a word stands for. */
const WORDS = new Map();
for (const [group, all] of Object.entries(ALL)) {
  GROUPS[group] = all.trim().split(/[|\n]/).map((one) => {
    const [, e, name, more = ''] = one.match(/^(\S+) ([^;]+)(?:; (.+))?$/);
    if (!name.includes(' ')) WORDS.set(name, e);
    for (const w of more.split(' ').filter(Boolean)) WORDS.set(w, e);
    return { e, name: name[0].toUpperCase() + name.slice(1) };
  });
}
export const emojiFor = (word) => WORDS.get(word.toLowerCase());

// --- skin ------------------------------------------------------------------------------------

export const TONES = ['', '\u{1f3fb}', '\u{1f3fc}', '\u{1f3fd}', '\u{1f3fe}', '\u{1f3ff}'];
/** The same with that skin, if it has any. */
export function toned(e, tone) {
  const first = String.fromCodePoint(e.codePointAt(0));
  if (!tone || !/\p{Emoji_Modifier_Base}/u.test(first)) return e;
  const made = first + TONES[tone] + e.slice(first.length).replace(/^\ufe0f/, '');
  // Some have it in Unicode's list only without.
  return can(made) ? made : e;
}

// --- what this PC can show --------------------------------------------------------------------

/** The newer ones, by the year they came. Windows learns a year at once, so the first of each speaks for the rest. */
const NEWER = [
  '🥲 😶‍🌫️ 😮‍💨 😵‍💫 🥸 🤌 🫀 🫁 🥷 🫂 🐈‍⬛ 🦬 🦣 🦫 🐻‍❄️ 🦤 🪶 🦭 🪲 🪳 🪰 🪱 🪴 🪨 🪵 🫐 🫒 🫑 🫓 🫔 🫕 🫖 🧋 🪄 🪅 🪆 🪡 🪢 🪗 🪘 🛻 🛼 🛖 🩴 🪖 🪙 🪃 🪚 🪛 🪝 🪜 🛗 🪞 🪟 🪠 🪤 🪣 🪥 🪦 🪧 ❤️‍🔥 ❤️‍🩹 ⚧️ 🏳️‍⚧️',
  '🫠 🫢 🫣 🫡 🫥 🫤 🫱 🫲 🫰 🫵 🫶 🫳 🫴 🫦 🧌 🪸 🪷 🪹 🪺 🫘 🫗 🫙 🪬 🪩 🛝 🛞 🛟 🪫 🩼 🩻 🫧 🟰',
  '🫨 🫷 🫸 🫎 🫏 🪽 🐦‍⬛ 🪿 🪼 🪻 🫚 🫛 🪇 🪈 🪭 🩷 🩵 🩶 🛜',
  '🐦‍🔥 🍋‍🟩',
  '🫩',
].map((l) => l.split(' '));
let missing;
export function can(e) {
  missing ??= new Set(NEWER.filter(([first]) => !drawable(first)).flat());
  return !missing.has(e);
}
/** Windows shows a box for one it doesn't know, or several side by side for another. */
function drawable(e) {
  const c = Object.assign(document.createElement('canvas'), { width: 48, height: 24 }).getContext('2d', { willReadFrequently: true });
  c.font = '16px "Segoe UI Emoji"';
  const drawn = (e) => {
    c.clearRect(0, 0, 48, 24);
    c.fillText(e, 2, 18);
    return String(c.getImageData(0, 0, 48, 24).data);
  };
  // Nothing has this number, so what is drawn for it is the box.
  return c.measureText(e).width < c.measureText('😀').width * 1.5 && drawn(e) !== drawn('\u{1fafe}');
}
