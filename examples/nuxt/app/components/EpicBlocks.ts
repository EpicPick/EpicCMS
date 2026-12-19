import { defineComponent, type PropType } from 'vue';
import type { EpicNestedBlock } from '~/epic/epiccms';
import { blocks, type Refs } from '~/epic/blocks';

export default defineComponent({
  props: {
    blocks: { type: Array as PropType<EpicNestedBlock[]>, default: () => [] },
    refs: { type: Object as PropType<Refs>, default: () => ({}) },
  },
  setup: (props) => () => blocks(props.blocks, props.refs),
});
